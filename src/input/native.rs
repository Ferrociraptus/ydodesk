//! Explicit direct Wayland transport. No retries through another backend.
use super::InputReceipt;
use super::{Event, check_unlocked, plan::Plan};
use crate::Result;
use std::{
    collections::BTreeMap,
    io::{Seek, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_output::WlOutput,
        wl_pointer::{Axis, ButtonState},
        wl_registry::WlRegistry,
        wl_seat::WlSeat,
    },
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1 as Outputs,
    zxdg_output_v1::{Event as OutputEvent, ZxdgOutputV1 as Output},
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1 as Pointers,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1 as Pointer,
};

mod keyboard {
    #[expect(
        clippy::single_component_path_imports,
        reason = "scanner resolves super::wayland_client"
    )]
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/virtual-keyboard-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/virtual-keyboard-unstable-v1.xml");
}
use keyboard::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 as Keyboards,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1 as Keyboard,
};

#[derive(Default)]
struct Rect {
    position: Option<(i32, i32)>,
    size: Option<(i32, i32)>,
}
#[derive(Default)]
struct State(Vec<Rect>);
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlOutput);
delegate_noop!(State: ignore Outputs);
delegate_noop!(State: ignore Pointers);
delegate_noop!(State: ignore Pointer);
delegate_noop!(State: ignore Keyboards);
delegate_noop!(State: ignore Keyboard);

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<Output, usize> for State {
    fn event(
        s: &mut Self,
        _: &Output,
        event: OutputEvent,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            OutputEvent::LogicalPosition { x, y } => s.0[*i].position = Some((x, y)),
            OutputEvent::LogicalSize { width, height } => s.0[*i].size = Some((width, height)),
            _ => (),
        }
    }
}

// wlr normalizes against the bounding box of the whole layout. Reject gaps.
fn absolute(x: i32, y: i32) -> Result<[u32; 4]> {
    let bad = "layout_unavailable";
    // Short-lived registry: repeated requests must not accumulate bound
    // outputs and registry subscriptions on the device connection.
    let conn = Connection::connect_to_env().map_err(|_| bad)?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|_| bad)?;
    let q = queue.handle();
    let manager: Outputs = globals.bind(&q, 1..=3, ()).map_err(|_| bad)?;
    let mut state = State::default();
    for g in globals
        .contents()
        .clone_list()
        .iter()
        .filter(|g| g.interface == "wl_output")
    {
        let output: WlOutput = globals.registry().bind(g.name, g.version.min(4), &q, ());
        manager.get_xdg_output(&output, &q, state.0.len());
        state.0.push(Rect::default());
    }
    queue.roundtrip(&mut state).map_err(|_| bad)?;
    let (mut left, mut top, mut right, mut bottom) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    let mut inside = false;
    for r in state.0 {
        let (a, b) = r.position.ok_or(bad)?;
        let (w, h) = r.size.filter(|(w, h)| *w > 0 && *h > 0).ok_or(bad)?;
        let (a, b) = (i64::from(a), i64::from(b));
        let (c, d) = (a + i64::from(w), b + i64::from(h));
        inside |= (a..c).contains(&i64::from(x)) && (b..d).contains(&i64::from(y));
        left = left.min(a);
        top = top.min(b);
        right = right.max(c);
        bottom = bottom.max(d);
    }
    if !inside {
        return Err("outside_output");
    }
    // Target the pixel center so float normalization cannot land just
    // below an integer boundary in the receiving client.
    let w = u32::try_from(2 * (right - left)).map_err(|_| bad)?;
    let h = u32::try_from(2 * (bottom - top)).map_err(|_| bad)?;
    Ok([
        2 * (i64::from(x) - left) as u32 + 1,
        2 * (i64::from(y) - top) as u32 + 1,
        w,
        h,
    ])
}

pub(super) struct Devices {
    conn: Connection,
    keyboard: Option<Keyboard>,
    pointer: Option<Pointer>,
    start: Instant,
}

use super::plan::KEY;

// Also release on cancellation while sleeping or waiting for the lock check.
struct Held<'a>(&'a Devices, Vec<(&'static str, u32)>);
impl Drop for Held<'_> {
    fn drop(&mut self) {
        let time = self.0.start.elapsed().as_millis() as u32;
        for (method, code) in self.1.drain(..).rev() {
            if method == KEY {
                let k = self.0.keyboard.as_ref().unwrap();
                k.key(time, code, 0);
                k.modifiers(0, 0, 0, 0);
            } else {
                let p = self.0.pointer.as_ref().unwrap();
                p.button(time, code, ButtonState::Released);
                p.frame();
            }
        }
        let _ = self.0.conn.flush();
    }
}
fn modifier(sym: i32) -> u32 {
    match sym {
        0xffe1 | 0xffe2 => 1,
        0xffe3 | 0xffe4 => 4,
        0xffe9 | 0xffea => 8,
        0xffeb | 0xffec => 64,
        _ => 0,
    }
}

impl Devices {
    pub async fn open(mask: u32) -> Result<Self> {
        tokio::task::spawn_blocking(move || {
            let conn = Connection::connect_to_env().map_err(|_| "wayland_unavailable")?;
            let (g, queue) = registry_queue_init::<State>(&conn).map_err(|_| "wayland_failed")?;
            let q = queue.handle();
            if g.contents()
                .with_list(|l| l.iter().filter(|i| i.interface == "wl_seat").count())
                != 1
            {
                return Err("single_seat_required");
            }
            let seat: WlSeat = g.bind(&q, 1..=1, ()).map_err(|_| "seat_unavailable")?;
            let keyboard = if mask & 1 != 0 {
                let m: Keyboards = g
                    .bind(&q, 1..=1, ())
                    .map_err(|_| "virtual_keyboard_unavailable")?;
                Some(m.create_virtual_keyboard(&seat, &q, ()))
            } else {
                None
            };
            let pointer = if mask & 2 != 0 {
                let m: Pointers = g
                    .bind(&q, 1..=2, ())
                    .map_err(|_| "virtual_pointer_unavailable")?;
                Some(m.create_virtual_pointer(Some(&seat), &q, ()))
            } else {
                None
            };
            let devices = Self {
                conn,
                keyboard,
                pointer,
                start: Instant::now(),
            };
            if devices.keyboard.is_some() {
                // Connect new clients to a valid map even before the first key.
                devices.keymap(&[Event::Edge(KEY, 0xff1b, true)], false)?;
            }
            devices.conn.roundtrip().map_err(|_| "wayland_failed")?;
            Ok(devices)
        })
        .await
        .map_err(|_| "wayland_failed")?
    }

    // Only numeric keysyms enter the map. The virtual keyboard owns its XKB
    // state, so send explicit modifier masks as well as key transitions.
    fn keymap(&self, events: &[Event], literal: bool) -> Result<BTreeMap<i32, u32>> {
        let mut codes = BTreeMap::new();
        let mut names = String::new();
        let mut symbols = String::new();
        for event in events {
            if let Event::Edge(KEY, sym, true) = *event
                && !codes.contains_key(&sym)
            {
                // Like wtype, reuse printable physical positions for literal text.
                // Some clients handle Escape and function key positions specially.
                let code = if literal {
                    let Some(key) = (2..=11)
                        .chain(16..=25)
                        .chain(30..=38)
                        .chain(44..=50)
                        .nth(codes.len())
                    else {
                        break;
                    };
                    key
                } else {
                    codes.len() as u32 + 1
                };
                codes.insert(sym, code);
                names.push_str(&format!("<K{code}> = {}; ", code + 8));
                let shift = if (97..=122).contains(&sym) {
                    sym - 32
                } else {
                    sym
                };
                symbols.push_str(&format!("key <K{code}> {{ [ 0x{sym:x}, 0x{shift:x} ] }}; "));
            }
        }
        if !codes.is_empty() {
            let map = format!(
                r#"xkb_keymap {{
                xkb_keycodes {{ minimum=8; maximum=767; {names} }};
                xkb_types {{ include "complete" }};
                xkb_compatibility {{ include "complete" }};
                xkb_symbols {{ {symbols} }};
            }};"#
            );
            let mut file = tempfile::tempfile().map_err(|_| "keymap_failed")?;
            file.write_all(map.as_bytes())
                .and_then(|_| file.write_all(&[0]))
                .and_then(|_| file.rewind())
                .map_err(|_| "keymap_failed")?;
            self.keyboard
                .as_ref()
                .unwrap()
                .keymap(1, file.as_fd(), map.len() as u32 + 1);
        }
        Ok(codes)
    }

    pub async fn send(&self, plan: Plan) -> Result<InputReceipt> {
        for e in &plan.events {
            match *e {
                Event::Move(_, _, ms) if plan.target.is_some() && ms != 0 => {
                    return Err("absolute_duration_unsupported");
                }
                Event::Move(x, y, _)
                    if plan.target.is_none()
                        && x.unsigned_abs().max(y.unsigned_abs()) > 8_000_000 =>
                {
                    return Err("invalid_motion");
                }
                Event::Scroll(_, n) if n.unsigned_abs() > 100_000 => return Err("invalid_scroll"),
                _ => (),
            }
        }
        let target = if let Some((x, y)) = plan.target {
            Some(
                tokio::task::spawn_blocking(move || absolute(x, y))
                    .await
                    .map_err(|_| "wayland_failed")??,
            )
        } else {
            None
        };
        let mut codes = self.keymap(&plan.events, plan.literal)?;
        let mut mods = BTreeMap::new();
        let mut held = Held(self, Vec::new());
        let time = || self.start.elapsed().as_millis() as u32;
        let flush = || self.conn.flush().map_err(|_| "outcome_unknown");
        let pointer = || self.pointer.as_ref().unwrap();
        let mut recheck = false;
        for (i, event) in plan.events.iter().copied().enumerate() {
            if plan.literal
                && let Event::Edge(KEY, sym, true) = event
                && !codes.contains_key(&sym)
            {
                // Only Type plans contain independent pairs. Never remap a held chord.
                if !held.1.is_empty() {
                    return Err("unbalanced_input");
                }
                codes = self.keymap(&plan.events[i..], true)?;
            }
            crate::agent::guard().await?;
            if recheck || i % 32 == 0 {
                check_unlocked().await.map_err(|_| "outcome_unknown")?;
            }
            recheck = matches!(event, Event::Pause(_));
            if let Event::Edge(method, code, down) = event {
                let id = (
                    method,
                    if method == KEY {
                        codes[&code]
                    } else {
                        code as u32
                    },
                );
                if down {
                    held.1.push(id);
                } else {
                    held.1.retain(|pair| *pair != id);
                }
            }
            match event {
                Event::Pause(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                Event::Edge(KEY, sym, down) => {
                    let k = self.keyboard.as_ref().unwrap();
                    k.key(time(), codes[&sym], down.into());
                    if modifier(sym) != 0 {
                        mods.insert(sym, if down { modifier(sym) } else { 0 });
                        k.modifiers(mods.values().fold(0, |a, b| a | b), 0, 0, 0);
                    }
                }
                Event::Edge(_, code, down) => {
                    pointer().button(
                        time(),
                        code as u32,
                        if down {
                            ButtonState::Pressed
                        } else {
                            ButtonState::Released
                        },
                    );
                    pointer().frame();
                }
                Event::Move(x, y, ms) => {
                    if let Some([a, b, w, h]) = target {
                        pointer().motion_absolute(time(), a, b, w, h);
                        pointer().frame();
                    } else {
                        let n = ms.div_ceil(16).max(1);
                        let start = tokio::time::Instant::now();
                        let mut last = (0., 0.);
                        for i in 1..=n {
                            if ms != 0 {
                                tokio::time::sleep_until(start + Duration::from_millis(ms * i / n))
                                    .await;
                            }
                            if i % 16 == 0 {
                                crate::agent::guard().await?;
                                check_unlocked().await.map_err(|_| "outcome_unknown")?;
                            }
                            let t = i as f64 / n as f64;
                            let d = t * t * (3. - 2. * t);
                            let next = ((x as f64 * d).round(), (y as f64 * d).round());
                            pointer().motion(time(), next.0 - last.0, next.1 - last.1);
                            pointer().frame();
                            flush()?;
                            last = next;
                        }
                    }
                }
                Event::Scroll(axis, n) => {
                    pointer().axis_discrete(
                        time(),
                        if axis == 0 {
                            Axis::VerticalScroll
                        } else {
                            Axis::HorizontalScroll
                        },
                        n as f64 * 15.,
                        n,
                    );
                    pointer().frame();
                }
            }
            flush()?;
            if plan.literal && matches!(event, Event::Edge(..)) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }
        let c = self.conn.clone();
        tokio::task::spawn_blocking(move || c.roundtrip())
            .await
            .map_err(|_| "outcome_unknown")?
            .map_err(|_| "outcome_unknown")?;
        Ok(InputReceipt {
            sent: true,
            backend: Some("wayland"),
            verified: target.map(|_| false),
            end: None,
        })
    }
}
