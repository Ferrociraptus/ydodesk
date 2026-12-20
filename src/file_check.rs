//! Independent save checks. Never return file contents or execute a save action.
use crate::Result;
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use tokio::time::{Duration, Instant, sleep};

const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub(crate) struct VerifyFile {
    path: PathBuf,
    /// Exact UTF-8 bytes.
    #[arg(long)]
    text: Option<String>,
    /// Compare bytes against a distinct regular file.
    #[arg(long)]
    same_as: Option<PathBuf>,
    /// Check size only. Does not verify contents.
    #[arg(long)]
    #[serde(default)]
    nonempty: bool,
    /// Accept one additional LF or CRLF after expected text.
    #[arg(long)]
    #[serde(default)]
    allow_final_newline: bool,
    /// Poll for up to 4000 ms (default 500, zero for one sample).
    #[arg(long)]
    timeout_ms: Option<u64>,
}

#[derive(serde::Serialize)]
pub(crate) struct Receipt {
    matched: bool,
    bytes: u64,
    status: &'static str,
}

fn regular(path: &Path) -> Result<(File, Metadata)> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "missing",
            _ => "unsafe_file",
        })?;
    let meta = file.metadata().map_err(|_| "unsafe_file")?;
    if !meta.is_file() {
        return Err("unsafe_file");
    }
    Ok((file, meta))
}

fn contents(file: File, meta: &Metadata) -> Result<Vec<u8>> {
    if meta.len() > MAX_BYTES {
        return Err("file_too_large");
    }
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|_| "unsafe_file")?;
    if data.len() as u64 != meta.len() {
        return Err("file_changed");
    }
    Ok(data)
}

impl VerifyFile {
    pub fn validate(&self) -> Result<()> {
        if [self.text.is_some(), self.same_as.is_some(), self.nonempty]
            .into_iter()
            .filter(|v| *v)
            .count()
            != 1
            || self.allow_final_newline && self.text.is_none()
            || self.timeout_ms.unwrap_or_default() > 4000
            || self.path.as_os_str().is_empty()
        {
            return Err("invalid_file_check");
        }
        Ok(())
    }

    fn sample(&self) -> Result<Receipt> {
        let (file, meta) = regular(&self.path)?;
        let bytes = meta.len();
        let matched = if let Some(text) = &self.text {
            let data = contents(file, &meta)?;
            data == text.as_bytes()
                || self.allow_final_newline
                    && matches!(data.strip_prefix(text.as_bytes()), Some(b"\n" | b"\r\n"))
        } else if let Some(path) = &self.same_as {
            let (other, reference) = regular(path)?;
            if (reference.dev(), reference.ino()) == (meta.dev(), meta.ino()) {
                return Err("same_file");
            }
            bytes == reference.len() && contents(file, &meta)? == contents(other, &reference)?
        } else {
            bytes > 0
        };
        let status = match (matched, bytes) {
            (true, _) => "verified",
            (false, 0) => "empty",
            _ => "different",
        };
        Ok(Receipt {
            matched,
            bytes,
            status,
        })
    }

    pub async fn run(self) -> Result<Receipt> {
        self.validate()?;
        let deadline = Instant::now() + Duration::from_millis(self.timeout_ms.unwrap_or(500));
        let mut request = self;
        loop {
            let (next, result) = tokio::task::spawn_blocking(move || {
                let result = request.sample();
                (request, result)
            })
            .await
            .map_err(|_| "unsafe_file")?;
            let receipt = match result {
                Err(status @ ("missing" | "file_changed")) => Receipt {
                    matched: false,
                    bytes: 0,
                    status,
                },
                other => other?,
            };
            if receipt.matched || Instant::now() >= deadline {
                return Ok(receipt);
            }
            sleep(
                Duration::from_millis(50).min(deadline.saturating_duration_since(Instant::now())),
            )
            .await;
            request = next;
        }
    }
}
