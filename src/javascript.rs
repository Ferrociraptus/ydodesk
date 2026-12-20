//! A disposable Boa process speaks bounded JSON Lines to a PID-scoped broker.
use crate::{DesktopBackend, Result};
use boa_engine::{
    Context, JsNativeError, JsValue, NativeFunction, Source, js_string, object::ObjectInitializer,
    property::Attribute,
};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule,
};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const LIMIT: usize = 65536;
const BAD: &str = "js_protocol";

pub(crate) type Args = std::collections::BTreeMap<String, Value>;

pub(crate) fn parse_args(raw: &str) -> Result<Args> {
    serde_json::from_str(raw).map_err(|_| "js_arguments")
}

struct Script {
    source: String,
    pid: u32,
    write: bool,
}

#[derive(Default)]
pub(crate) struct Scripts(std::sync::Mutex<std::collections::HashMap<String, Script>>);

impl Scripts {
    // Only immutable source and its scope survive. Each run gets a new worker and arguments.
    fn resolve(
        &self,
        name: Option<String>,
        source: Option<String>,
        pid: Option<u32>,
        write: bool,
    ) -> Result<String> {
        if source
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.len() > 32768)
            || pid == Some(0)
        {
            return Err("invalid_script");
        }
        let Some(name) = name else {
            return source.ok_or("invalid_script");
        };
        if !(1..=32).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err("js_invalid_name");
        }
        let pid = pid.ok_or("js_scope_mismatch")?;
        let mut scripts = self.0.lock().map_err(|_| BAD)?;
        if let Some(script) = scripts.get(&name) {
            if source.is_some() {
                return Err("js_name_taken");
            }
            if script.pid != pid || script.write != write {
                return Err("js_scope_mismatch");
            }
            return Ok(script.source.clone());
        }
        let source = source.ok_or("js_name_unknown")?;
        if scripts.len() >= 16 {
            return Err("js_registry_full");
        }
        scripts.insert(
            name,
            Script {
                source: source.clone(),
                pid,
                write,
            },
        );
        Ok(source)
    }
}

fn filter() -> Result<BpfProgram> {
    use libc::*;
    let restricted = |fd| {
        SeccompRule::new(vec![
            SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, fd).unwrap(),
        ])
        .unwrap()
    };
    let mut rules = std::collections::BTreeMap::new();
    for syscall in [
        SYS_exit,
        SYS_exit_group,
        SYS_brk,
        SYS_munmap,
        SYS_mremap,
        SYS_madvise,
        SYS_futex,
        SYS_getrandom,
        SYS_clock_gettime,
        SYS_rt_sigreturn,
        SYS_rt_sigprocmask,
        SYS_sigaltstack,
        SYS_getpid,
        SYS_gettid,
        SYS_mprotect,
    ] {
        rules.insert(syscall, vec![]);
    }
    rules.insert(SYS_read, vec![restricted(0)]);
    rules.insert(SYS_write, vec![restricted(1)]);
    // Only anonymous memory. No files, sockets, process creation or execution.
    let flag = MAP_ANONYMOUS as u64;
    let anon = SeccompCondition::new(
        3,
        SeccompCmpArgLen::Dword,
        SeccompCmpOp::MaskedEq(flag),
        flag,
    )
    .unwrap();
    rules.insert(SYS_mmap, vec![SeccompRule::new(vec![anon]).unwrap()]);
    let bad = "js_sandbox";
    SeccompFilter::new(
        rules,
        SeccompAction::Errno(EPERM as u32),
        SeccompAction::Allow,
        std::env::consts::ARCH.try_into().map_err(|_| bad)?,
    )
    .and_then(TryInto::try_into)
    .map_err(|_| bad)
}

fn resource_limits(
    apply: impl Fn(rustix::process::Resource, rustix::process::Rlimit) -> rustix::io::Result<()>,
) -> Result<()> {
    use rustix::process::{Resource, Rlimit};
    for (resource, n) in [
        (Resource::Core, 0),
        (Resource::Cpu, 3),
        (Resource::As, 256 * 1024 * 1024),
    ] {
        apply(
            resource,
            Rlimit {
                current: Some(n),
                maximum: Some(n),
            },
        )
        .map_err(|_| "js_sandbox")?;
    }
    Ok(())
}

fn sandbox() -> Result<()> {
    resource_limits(rustix::process::setrlimit)?;
    seccompiler::apply_filter(&filter()?).map_err(|_| "js_sandbox")
}

fn exchange(msg: Value) -> Result<Value> {
    transact(msg, io::stdin().lock(), io::stdout())
}

fn transact(msg: Value, mut input: impl BufRead, mut output: impl Write) -> Result<Value> {
    let request = msg.to_string();
    if request.len() > LIMIT {
        return Err(BAD);
    }
    writeln!(output, "{request}").map_err(|_| BAD)?;
    let mut reply = String::new();
    input.read_line(&mut reply).map_err(|_| BAD)?;
    serde_json::from_str(&reply).map_err(|_| BAD)
}

type Bridge = fn(Value) -> Result<Value>;
fn api(ctx: &mut Context, id: Option<&str>, call: Bridge) -> JsValue {
    let mut obj = ObjectInitializer::new(ctx);
    let methods: &[&'static str] = if let Some(id) = id {
        obj.property(js_string!("id"), js_string!(id), Attribute::ENUMERABLE);
        &[
            "inspect", "read", "waitFor", "focus", "fill", "setValue", "click", "act",
        ]
    } else {
        &[
            "ui",
            "find",
            "getByRole",
            "element",
            "color",
            "dialog",
            "window",
            "bind",
            "transition",
            "refocus",
            "waitMs",
            "key",
            "click",
            "strokes",
        ]
    };
    for &method in methods {
        let is_element = id.is_some();
        let function = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let bad = || JsNativeError::typ().with_message("invalid arguments");
            if args.len() > 2 {
                return Err(bad().into());
            }
            let mut params = vec![];
            for arg in args {
                params.push(arg.to_json(ctx)?.ok_or_else(bad)?);
            }
            let target = if is_element {
                Some(
                    this.as_object()
                        .ok_or_else(bad)?
                        .get(js_string!("id"), ctx)?
                        .as_string()
                        .ok_or_else(bad)?
                        .to_std_string_escaped(),
                )
            } else {
                None
            };
            let result =
                call(json!({"method":method,"args":params,"id":target})).map_err(|_| bad())?;
            if matches!(method, "getByRole" | "element") {
                return Ok(api(ctx, Some(result.as_str().ok_or_else(bad)?), call));
            }
            JsValue::from_json(&result, ctx)
        });
        obj.function(function, js_string!(method), 0);
    }
    if id.is_none() {
        obj.function(apply_and_verify(call), js_string!("applyAndVerify"), 2);
    }
    obj.build().into()
}

// Keep the callback inside Boa. Only the typed dialog request crosses the broker.
fn apply_and_verify(call: Bridge) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, ctx| {
        let invalid =
            || JsNativeError::typ().with_message("expected button id and synchronous check");
        let [id, check] = args else {
            return Err(invalid().into());
        };
        let id = id.as_string().ok_or_else(invalid)?.to_std_string_escaped();
        let check = check.as_callable().ok_or_else(invalid)?;
        let reply = call(json!({"method":"dialog","args":[{"id":id,"action":"accept"}]}))
            .map_err(|_| invalid())?;
        if reply["closed"] != true || reply["accepted"] != true {
            return Ok(JsValue::from(false));
        }
        let result = check.call(&JsValue::undefined(), &[], ctx)?;
        Ok(JsValue::from(result.as_boolean().ok_or_else(invalid)?))
    })
}

#[cfg(test)]
fn evaluate(source: &str, call: Bridge) -> Result<Value> {
    evaluate_with_args(source, &json!({}), call)
}

fn evaluate_with_args(source: &str, args: &Value, call: Bridge) -> Result<Value> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(100_000);
    ctx.runtime_limits_mut().set_recursion_limit(128);
    let desktop = api(&mut ctx, None, call);
    ctx.register_global_property(js_string!("desktop"), desktop, Attribute::empty())
        .map_err(|_| BAD)?;
    let args = JsValue::from_json(args, &mut ctx).map_err(|_| "js_arguments")?;
    ctx.register_global_property(js_string!("args"), args, Attribute::CONFIGURABLE)
        .map_err(|_| BAD)?;
    let value = ctx
        .eval(Source::from_bytes(source))
        .map_err(|_| "js_exception")?;
    if value.is_promise() {
        return Err("js_async_unsupported");
    }
    Ok(value
        .to_json(&mut ctx)
        .map_err(|_| "js_result")?
        .unwrap_or(Value::Null))
}

fn finish(input: impl BufRead) -> Result<Value> {
    let mut source = String::new();
    std::io::Read::take(input, LIMIT as u64 * 4)
        .read_line(&mut source)
        .map_err(|_| BAD)?;
    let (code, args): (String, Value) = serde_json::from_str(&source).map_err(|_| BAD)?;
    evaluate_with_args(&code, &args, exchange)
}

fn response(result: Result<Value>) -> Value {
    match result {
        Ok(v) => json!({"result":v}),
        Err(e) => json!({"failure":e}),
    }
}

pub fn worker() -> ExitCode {
    let result = response(sandbox().and_then(|_| finish(io::stdin().lock())));
    println!("{result}");
    ExitCode::SUCCESS
}

fn options(arg: Option<&Value>, allowed: &[&str]) -> Result<Value> {
    let value = arg.cloned().unwrap_or(json!({}));
    if !value
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
    {
        return Err("js_arguments");
    }
    Ok(value)
}

impl DesktopBackend {
    // The outer JS execution holds the session lock. Only an explicit bind can
    // establish a target, and existing bindings cannot be silently replaced.
    async fn js_window(
        &self,
        method: &str,
        args: &[Value],
        pid: u32,
        write: bool,
    ) -> Result<Value> {
        let bad = "js_arguments";
        if method == "window" {
            let row = crate::agent::active().await?;
            if row.pid != Some(pid) {
                return Err("wrong_app");
            }
            return Ok(json!({
                "id":row.id,"pid":pid,"geometry":row.geometry,"client_geometry":row.client_geometry
            }));
        }
        if !write {
            return Err("read_only");
        }
        let binding = self.agent.binding().await?;
        if method == "bind" && !binding.bound {
            return Ok(json!(
                self.dispatch(
                    crate::Command::Target {
                        window: None,
                        pid: Some(pid),
                        clear: false,
                        recover: false,
                        transition: None,
                    },
                    true
                )
                .await?
            ));
        }
        if binding.pid != Some(pid) {
            return Err("invalid_target");
        }
        let value = args.first().ok_or(bad);
        let request = match method {
            "refocus" => json!({"cmd":"refocus"}),
            "transition" => match value?.as_str() {
                Some("dialog") => json!({"cmd":"target","transition":"dialog",
                    "window":crate::agent::active().await?.id}),
                Some("parent") => json!({"cmd":"target","transition":"parent"}),
                _ => return Err(bad),
            },
            "bind" if binding.active == Some(true) => return Ok(json!(binding)),
            "bind" => return Err("target_lost"),
            "key" => json!({"cmd":"key","chord":value?}),
            "click" | "strokes" => {
                let mut req = value?.clone();
                let outside = |v: &Value| v.get("space").is_some_and(|s| s != "client");
                if !req.is_object()
                    || outside(&req)
                    || req["paths"]
                        .as_array()
                        .is_some_and(|paths| paths.iter().any(outside))
                    || method == "click" && (req["x"].is_null() || req["y"].is_null())
                {
                    return Err(bad);
                }
                req["space"] = json!("client");
                req["cmd"] = json!(method);
                req
            }
            _ => return Err(BAD),
        };
        let cmd = serde_json::from_value(request).map_err(|_| bad)?;
        Ok(json!(self.dispatch(cmd, true).await?))
    }

    async fn js_call(&self, msg: Value, pid: u32, write: bool) -> Result<Value> {
        let method = msg["method"].as_str().ok_or(BAD)?;
        let args = msg["args"].as_array().ok_or(BAD)?;
        let bad = "js_arguments";
        let arg = || args.first().and_then(Value::as_str).ok_or(bad);
        let locator = method == "getByRole";
        if method == "waitMs" {
            let ms = args
                .first()
                .and_then(Value::as_u64)
                .filter(|n| *n <= 1000)
                .ok_or(bad)?;
            tokio::time::sleep(Duration::from_millis(ms)).await;
            return Ok(Value::Null);
        }
        if matches!(
            method,
            "window" | "bind" | "refocus" | "transition" | "key" | "strokes"
        ) || method == "click" && msg["id"].is_null()
        {
            return self.js_window(method, args, pid, write).await;
        }
        let mut req = match method {
            "ui" => options(
                args.first(),
                &[
                    "within",
                    "limit",
                    "all",
                    "bounds",
                    "diff",
                    "brief",
                    "role",
                    "focused",
                    "editable",
                    "active_dialog",
                    "interactive_only",
                    "roles",
                    "names",
                    "interfaces",
                    "regions",
                    "token_budget",
                    "fields",
                ],
            )?,
            "find" => options(
                args.first(),
                &[
                    "name",
                    "role",
                    "state",
                    "exact",
                    "within",
                    "limit",
                    "compact",
                    "bounds",
                    "timeout_ms",
                ],
            )?,
            "getByRole" => {
                let mut q = options(args.get(1), &["name", "within", "timeout_ms"])?;
                q["role"] = json!(arg()?);
                q["exact"] = json!(q.get("name").is_some());
                q["limit"] = json!(2);
                q
            }
            "color" => options(args.first(), &["red", "green", "blue", "set", "expect"])?,
            "dialog" => options(args.first(), &["id", "action"])?,
            "element" => json!({"id":arg()?}),
            "read" => options(args.first(), &["limit", "offset"])?,
            "waitFor" => options(args.first(), &["text", "value", "state", "timeout_ms"])?,
            "inspect" | "focus" | "click" => json!({}),
            "fill" => json!({"value":arg()?}),
            "act" => json!({"action":arg()?}),
            "setValue" => json!({"value":args.first().ok_or(bad)?}),
            _ => return Err(BAD),
        };
        let scoped = matches!(method, "ui" | "find" | "getByRole");
        if scoped {
            req["pid"] = json!(pid);
        } else if !matches!(method, "element" | "color" | "dialog") {
            req["id"] = msg["id"].clone();
        }
        for field in ["within", "id", "red", "green", "blue"] {
            if let Some(raw) = req.get(field) {
                let full = self.agent.resolve(raw.as_str().ok_or(bad)?).await?;
                if !full.starts_with(&format!("{pid}:")) {
                    return Err("wrong_app");
                }
                req[field] = json!(full);
            }
        }
        if method == "element" {
            return Ok(req["id"].take());
        }
        req["cmd"] = json!(match method {
            "getByRole" => "find",
            "waitFor" => "wait",
            "click" => "act",
            "fill" => "text",
            "setValue" => "set-value",
            s => s,
        });
        let cmd = serde_json::from_value(req).map_err(|_| bad)?;
        let mut out = json!(self.dispatch(cmd, write).await?);
        if locator {
            let items = out["items"].as_array().ok_or(BAD)?;
            if out["truncated"] == true || out["skipped"] != 0 || items.len() > 1 {
                return Err("ambiguous_target");
            }
            if items.is_empty() {
                return Err("element_not_found");
            }
            return Ok(out["items"][0]["id"].take());
        }
        Ok(out)
    }

    pub async fn javascript(
        &self,
        source: Option<String>,
        name: Option<String>,
        args: Args,
        mut pid: Option<u32>,
        write: bool,
    ) -> Result<Value> {
        if serde_json::to_vec(&args).map_err(|_| "js_arguments")?.len() > 8192 {
            return Err("js_arguments");
        }
        let source = self.scripts.resolve(name, source, pid, write)?;
        let mut child = tokio::process::Command::new("/proc/self/exe")
            .arg("__js_worker")
            .env_clear()
            .current_dir("/")
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "js_sandbox")?;
        let mut input = child.stdin.take().ok_or(BAD)?;
        let mut output = BufReader::new(child.stdout.take().ok_or(BAD)?);
        tokio::time::timeout(Duration::from_secs(15), async {
            let mut reply = json!([source, args]);
            for count in 0..=32 {
                let payload = format!("{reply}\n");
                if payload.len() > 1024 * 1024 {
                    return Err("js_result_limit");
                }
                input.write_all(payload.as_bytes()).await.map_err(|_| BAD)?;
                let mut line = String::new();
                (&mut output)
                    .take(LIMIT as u64 + 1)
                    .read_line(&mut line)
                    .await
                    .map_err(|_| BAD)?;
                if line.is_empty() {
                    return Err("js_worker_stopped");
                }
                if line.len() > LIMIT {
                    return Err("js_result_limit");
                }
                let msg: Value = serde_json::from_str(&line).map_err(|_| BAD)?;
                if let Some(result) = msg.get("result") {
                    return Ok(json!({"result":result,"calls":count}));
                }
                if let Some(reason) = msg.get("failure") {
                    return Err(match reason.as_str() {
                        Some("js_sandbox") => "js_sandbox",
                        Some("js_async_unsupported") => "js_async_unsupported",
                        Some("js_result") => "js_result",
                        _ => "js_exception",
                    });
                }
                if count == 32 {
                    return Err("js_call_limit");
                }
                crate::input::check_unlocked().await?;
                let scope = match pid {
                    Some(p) => p,
                    None => {
                        let p = crate::agent::active().await?.pid.ok_or("pid_unavailable")?;
                        pid = Some(p);
                        p
                    }
                };
                reply = self.js_call(msg, scope, write).await?;
            }
            Err(BAD)
        })
        .await
        .map_err(|_| {
            if write {
                "outcome_unknown"
            } else {
                "js_timeout"
            }
        })?
    }
}

#[test]
fn named_script_capacity_and_reuse() {
    let scripts = Scripts::default();
    for index in 0..16 {
        assert!(
            scripts
                .resolve(Some(index.to_string()), Some("1".into()), Some(1), false)
                .is_ok()
        );
    }
    assert_eq!(
        scripts.resolve(Some("more".into()), Some("1".into()), Some(1), false),
        Err("js_registry_full")
    );
    assert_eq!(
        scripts
            .resolve(Some("0".into()), None, Some(1), false)
            .unwrap(),
        "1"
    );
}

#[test]
fn typed_bridge_and_limits() {
    use rustix::process::Resource;
    let seen = std::cell::RefCell::new(Vec::new());
    resource_limits(|resource, limit| {
        assert_eq!(limit.current, limit.maximum);
        seen.borrow_mut().push((resource, limit.maximum));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        seen.into_inner(),
        [
            (Resource::Core, Some(0)),
            (Resource::Cpu, Some(3)),
            (Resource::As, Some(268435456))
        ]
    );
    assert_eq!(
        resource_limits(|_, _| Err(rustix::io::Errno::PERM)),
        Err("js_sandbox")
    );
    assert!(!filter().unwrap().is_empty());
    let mut sent = Vec::new();
    assert_eq!(transact(json!(3), &b"5\n"[..], &mut sent), Ok(json!(5)));
    assert_eq!(sent, b"3\n");
    assert_eq!(
        response(finish(&b"[\"2+3\",{}]\n"[..])),
        json!({"result":5})
    );
    assert_eq!(response(finish(&b"bad"[..])), json!({"failure":BAD}));
    assert_eq!(
        response(finish(&b"[\"1n\",{}]"[..])),
        json!({"failure":"js_result"})
    );
    fn fake(message: Value) -> Result<Value> {
        match message["method"].as_str().unwrap() {
            "getByRole" | "element" => Ok(json!("example")),
            "read" => Ok(json!({"text":"test"})),
            "dialog" => Ok(json!({"accepted":true,"closed":message["args"][0]["id"]=="@1"})),
            _ => Err(BAD),
        }
    }
    assert_eq!(
        evaluate(
            "desktop.getByRole('entry',{name:'Search'}).read().text",
            fake
        ),
        Ok(json!("test"))
    );
    for (script, expected) in [
        (
            "desktop.applyAndVerify('@1',()=>desktop.element('x').read().text==='test')",
            true,
        ),
        ("desktop.applyAndVerify('@1',()=>false)", false),
        ("desktop.applyAndVerify('@2',()=>{throw 0})", false),
    ] {
        assert_eq!(evaluate(script, fake), Ok(json!(expected)));
    }
    for args in ["", "1,()=>true", "'@1',42", "'@1',()=>({})"] {
        assert!(evaluate(&format!("desktop.applyAndVerify({args})"), fake).is_err());
    }
    assert!(evaluate("desktop.ui()", fake).is_err());
    assert!(evaluate("desktop.find(1,2,3)", fake).is_err());
    assert!(evaluate("Promise.resolve(1)", fake).is_err());
    assert!(evaluate("while(true){}", fake).is_err());
    assert_eq!(exchange(json!("X".repeat(LIMIT))), Err(BAD));
}
