use crate::access::safe;
use hmh_core::{Code, Engine, Error};
use semver::Version;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const API: &str = "https://api.github.com/repos/Saktawdi/hello-my-harness/releases/latest";
const RELEASE: &str = "https://github.com/Saktawdi/hello-my-harness/releases/download";
const MAX: u64 = 64 * 1024 * 1024;
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Failure {
    Core(Error),
    Diagnostic { code: &'static str, params: Value },
}
impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self::Core(e)
    }
}
impl From<Code> for Failure {
    fn from(e: Code) -> Self {
        Self::Core(e.into())
    }
}
impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        let busy = cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33));
        Self::Diagnostic {
            code: if busy {
                "ERR_CLI_FILE_BUSY"
            } else {
                "ERR_CLI_FILE_IO"
            },
            params: json!({"kind":format!("{:?}",e.kind()),"os_code":e.raw_os_error()}),
        }
    }
}
impl std::fmt::Display for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Core(err) => std::fmt::Display::fmt(err, out),
            Self::Diagnostic { code, .. } => out.write_str(code),
        }
    }
}
impl Failure {
    fn mismatch() -> Self {
        Self::Diagnostic {
            code: "ERR_CLI_CHECKSUM_MISMATCH",
            params: json!({"stage":"verify_checksum","kind":"digest_mismatch"}),
        }
    }
    fn diagnostic(
        code: &'static str,
        stage: &'static str,
        kind: &str,
        status: Option<u16>,
    ) -> Self {
        Self::Diagnostic {
            code,
            params: json!({"stage":stage,"kind":kind,"status":status}),
        }
    }
    fn at(mut self, stage: &'static str) -> Self {
        let params = match &mut self {
            Self::Core(error) => &mut error.params,
            Self::Diagnostic { params, .. } => params,
        };
        if params.get("stage").is_none() {
            params["stage"] = json!(stage);
        }
        self
    }
    fn network(stage: &'static str, error: ureq::Error) -> Self {
        use ureq::Error as U;
        let (code, kind, status) = match error {
            U::StatusCode(status) => ("ERR_CLI_HTTP", "http_status", Some(status)),
            U::Tls(_) | U::Rustls(_) | U::TlsRequired | U::Pem(_) => ("ERR_CLI_TLS", "tls", None),
            U::Timeout(_) => ("ERR_CLI_TIMEOUT", "timeout", None),
            U::Io(ref error) if error.kind() == std::io::ErrorKind::TimedOut => {
                ("ERR_CLI_TIMEOUT", "timeout", None)
            }
            U::TooManyRedirects | U::RedirectFailed => ("ERR_CLI_REDIRECT", "redirect", None),
            U::InvalidProxyUrl | U::ConnectProxyFailed(_) => ("ERR_CLI_PROXY", "proxy", None),
            U::BodyExceedsLimit(_) => ("ERR_BUDGET", "body_limit", None),
            U::HostNotFound => ("ERR_CLI_NETWORK", "dns", None),
            U::Io(_) | U::ConnectionFailed => ("ERR_CLI_NETWORK", "connection", None),
            _ => ("ERR_CLI_NETWORK", "protocol", None),
        };
        Self::diagnostic(code, stage, kind, status)
    }
}
type Result<T> = std::result::Result<T, Failure>;
fn asset() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("hmh-x86_64-pc-windows-msvc.exe"),
        ("linux", "x86_64") => Ok("hmh-x86_64-unknown-linux-gnu"),
        ("macos", "aarch64") => Ok("hmh-aarch64-apple-darwin"),
        _ => Err(Code::ErrUnsupported.into()),
    }
}
fn get(url: &str, limit: u64, stage: &'static str) -> Result<Vec<u8>> {
    let client: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(10)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let mut response = client
        .get(url)
        .header(
            "User-Agent",
            concat!("hmh-desk/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|error| Failure::network(stage, error))?;
    if !response.status().is_success() {
        return Err(Failure::diagnostic(
            "ERR_CLI_HTTP",
            stage,
            "http_status",
            Some(response.status().as_u16()),
        ));
    }
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|error| Failure::network(stage, error))
}
fn release() -> Result<Version> {
    let meta: Value =
        serde_json::from_slice(&get(API, 2 << 20, "release_metadata")?).map_err(|_| {
            Failure::diagnostic(
                "ERR_CLI_RELEASE_FORMAT",
                "release_metadata",
                "invalid_json",
                None,
            )
        })?;
    let tag = meta["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or(Code::ErrSourceRef)?;
    let version = Version::parse(tag).map_err(|_| Code::ErrSourceRef)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || meta["draft"] != false
        || meta["prerelease"] != false
    {
        return Err(Code::ErrSourceRef.into());
    }
    let assets = meta["assets"].as_array().ok_or(Code::ErrSourceMissing)?;
    for name in [asset()?, "SHA256SUMS"] {
        if !assets.iter().any(|a| {
            a["name"] == name && a["browser_download_url"] == format!("{RELEASE}/v{version}/{name}")
        }) {
            return Err(Code::ErrSourceMissing.into());
        }
    }
    Ok(version)
}
fn verify(sums: &[u8], name: &str, bytes: &[u8]) -> Result<()> {
    let mut found = None;
    for row in std::str::from_utf8(sums)
        .map_err(|_| Failure::mismatch())?
        .lines()
    {
        let mut fields = row.split_ascii_whitespace();
        if let (Some(digest), Some(filename)) = (fields.next(), fields.next())
            && filename.strip_prefix('*').unwrap_or(filename) == name
        {
            if found.is_some()
                || fields.next().is_some()
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(Failure::mismatch());
            }
            found = Some(digest);
        }
    }
    if bytes.is_empty()
        || !found.is_some_and(|h| h.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(bytes))))
    {
        return Err(Failure::mismatch());
    }
    Ok(())
}
fn regular(path: &Path) -> Result<bool> {
    safe(path)?;
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(Code::ErrUnsafePath.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
struct Bin {
    target: PathBuf,
    new: PathBuf,
    old: PathBuf,
    windows: bool,
}
impl Bin {
    fn at(dir: &Path, windows: bool) -> Self {
        let name = if windows { "hmh.exe" } else { "hmh" };
        Self {
            target: dir.join(name),
            new: dir.join(format!("{name}.new")),
            old: dir.join(format!("{name}.old")),
            windows,
        }
    }
    fn recover(&self) -> Result<()> {
        let present = regular(&self.target)?;
        if self.windows && regular(&self.old)? {
            if present {
                let _ = fs::remove_file(&self.old);
            } else {
                fs::rename(&self.old, &self.target)?;
            }
        }
        if regular(&self.new)? {
            fs::remove_file(&self.new)?;
        }
        Ok(())
    }
    fn current(&self) -> Result<Option<Version>> {
        if !regular(&self.target)? {
            return Ok(None);
        }
        let mut command = Command::new(&self.target);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .arg("--version")
            .current_dir(self.target.parent().ok_or(Code::ErrUnsafePath)?)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let start = Instant::now();
        while child.try_wait()?.is_none() {
            if start.elapsed() > Duration::from_secs(4) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Code::ErrTimeout.into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            return Err(Code::ErrConfig.into());
        }
        let text = std::str::from_utf8(&out.stdout)
            .map_err(|_| Code::ErrConfig)?
            .trim();
        let v = text.strip_prefix("hmh ").ok_or(Code::ErrConfig)?;
        Ok(Some(
            Version::parse(v.trim_start_matches('v')).map_err(|_| Code::ErrConfig)?,
        ))
    }
    fn swap(&self) -> Result<()> {
        let move_old = self.windows && regular(&self.target)?;
        if move_old {
            if regular(&self.old)? {
                return Err(Code::ErrConflict.into());
            }
            fs::rename(&self.target, &self.old)?;
        }
        if let Err(err) = fs::rename(&self.new, &self.target) {
            if move_old {
                fs::rename(&self.old, &self.target)?;
            }
            return Err(err.into());
        }
        Ok(())
    }
    fn install(&self, sums: &[u8], name: &str, bytes: &[u8]) -> Result<()> {
        verify(sums, name, bytes)?;
        let mut tmp = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&self.new)?;
        let work = (|| {
            tmp.write_all(bytes)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                tmp.set_permissions(fs::Permissions::from_mode(0o755))?;
            }
            tmp.sync_all()?;
            drop(tmp);
            verify(sums, name, &fs::read(&self.new)?)?;
            self.swap()
        })();
        if work.is_err() {
            let _ = fs::remove_file(&self.new);
        }
        work
    }
}
fn locked(e: &Engine) -> Result<(Bin, File)> {
    let dir = e.data.join("bin");
    safe(&dir)?;
    fs::create_dir_all(&dir)?;
    safe(&dir)?;
    let lock = dir.join(".hmh-update.lock");
    safe(&lock)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)?;
    f.try_lock().map_err(|_| Code::ErrConflict)?;
    let bin = Bin::at(&dir, cfg!(windows));
    bin.recover()?;
    Ok((bin, f))
}
pub fn run(e: &Engine, expected: Option<&str>) -> Result<Value> {
    let (bin, _lock) = locked(e).map_err(|error| error.at("prepare_install"))?;
    let local = bin
        .current()
        .map_err(|error| error.at("read_local_version"))?;
    let name = asset()?;
    let latest = release().map_err(|error| error.at("release_metadata"))?;
    let mut current = local;
    let newer = current.as_ref().is_none_or(|v| v < &latest);
    if let Some(want) = expected {
        if !newer || want != latest.to_string() {
            return Err(Code::ErrConflict.into());
        }
        let prefix = format!("{RELEASE}/v{latest}");
        let manifest = get(&format!("{prefix}/SHA256SUMS"), 65536, "download_checksums")?;
        let payload = get(&format!("{prefix}/{name}"), MAX, "download_binary")?;
        bin.install(&manifest, name, &payload)
            .map_err(|error| error.at("install_binary"))?;
        current = Some(latest.clone());
    }
    Ok(
        json!({"current":current.map(|v|v.to_string()),"latest":latest.to_string(),"asset":name,"available":newer&&expected.is_none()}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row(n: &str) -> String {
        format!("{:x}  {n}\r\n", Sha256::digest(b"verified"))
    }
    #[test]
    fn download_errors_keep_safe_stage_and_status() {
        for (error, code) in [
            (ureq::Error::StatusCode(403), "ERR_CLI_HTTP"),
            (
                ureq::Error::Tls("certificate contents must never escape"),
                "ERR_CLI_TLS",
            ),
            (ureq::Error::TooManyRedirects, "ERR_CLI_REDIRECT"),
            (
                ureq::Error::ConnectProxyFailed("sensitive proxy".into()),
                "ERR_CLI_PROXY",
            ),
        ] {
            let value = serde_json::to_value(Failure::network("download_binary", error)).unwrap();
            assert_eq!(value["code"], code);
            assert_eq!(value["params"]["stage"], "download_binary");
            assert!(!value.to_string().contains("sensitive"));
            assert!(!value.to_string().contains("certificate contents"));
            if code == "ERR_CLI_HTTP" {
                assert_eq!(value["params"]["status"], 403);
            }
        }
    }
    #[test]
    #[ignore = "downloads the published platform binary without installing or executing it"]
    fn published_release_download_and_verify() {
        let version = release().unwrap();
        let name = asset().unwrap();
        let prefix = format!("{RELEASE}/v{version}");
        let sums = get(&format!("{prefix}/SHA256SUMS"), 65536, "download_checksums").unwrap();
        let binary = get(&format!("{prefix}/{name}"), MAX, "download_binary").unwrap();
        verify(&sums, name, &binary).unwrap();
    }
    #[test]
    fn checksum_exact_unique() {
        let r = row("hmh");
        assert!(verify(r.as_bytes(), "hmh", b"verified").is_ok());
        assert!(verify(r.replace("  ", " *").as_bytes(), "hmh", b"verified").is_ok());
        for bad in [
            r.repeat(2),
            row("other"),
            row("../hmh"),
            "bad  hmh".into(),
            format!("{} extra", r.trim()),
        ] {
            assert!(verify(bad.as_bytes(), "hmh", b"verified").is_err())
        }
    }
    #[test]
    fn mismatch_keeps_original() {
        let d = tempfile::tempdir().unwrap();
        let b = Bin::at(d.path(), true);
        fs::write(&b.target, b"safe").unwrap();
        let err = b
            .install(row("hmh").as_bytes(), "hmh", b"corrupt")
            .unwrap_err();
        assert_eq!(
            serde_json::to_value(err).unwrap()["code"],
            "ERR_CLI_CHECKSUM_MISMATCH"
        );
        assert!(!b.new.exists());
        assert_eq!(fs::read(b.target).unwrap(), b"safe")
    }
    #[test]
    fn windows_swap_recovery() {
        let d = tempfile::tempdir().unwrap();
        let b = Bin::at(d.path(), true);
        assert!(b.old.ends_with("hmh.exe.old") && b.new.ends_with("hmh.exe.new"));
        fs::write(&b.old, b"initial").unwrap();
        b.recover().unwrap();
        assert!(b.swap().is_err());
        assert_eq!(fs::read(&b.target).unwrap(), b"initial");
        b.install(row("hmh").as_bytes(), "hmh", b"verified")
            .unwrap();
        assert_eq!(fs::read(&b.old).unwrap(), b"initial");
        b.recover().unwrap();
        assert!(!b.old.exists());
        assert_eq!(fs::read(b.target).unwrap(), b"verified");
    }
    #[test]
    fn native_atomic_replace() {
        let d = tempfile::tempdir().unwrap();
        let b = Bin::at(d.path(), cfg!(windows));
        for _ in 0..2 {
            b.install(row("hmh").as_bytes(), "hmh", b"verified")
                .unwrap();
            assert!(!b.new.exists());
            assert_eq!(fs::read(&b.target).unwrap(), b"verified");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&b.target).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
    }
}
