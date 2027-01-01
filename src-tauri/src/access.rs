use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmh_core::{Code, Engine, Result, project, uat};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::Mutex,
};
use zeroize::Zeroizing;
#[derive(Default)]
pub struct Granted(pub Mutex<HashSet<(String, PathBuf)>>);
impl Granted {
    pub fn check(&self, kind: &str, path: &Path) -> Result<()> {
        safe(path)?;
        if !self
            .0
            .lock()
            .map_err(|_| Code::ErrConflict)?
            .contains(&(kind.into(), path.into()))
        {
            return Err(Code::ErrUnsafePath.into());
        }
        Ok(())
    }
}
pub fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
pub fn safe(p: &Path) -> Result<()> {
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(Code::ErrUnsafePath.into());
    }
    for dir in p.ancestors() {
        match fs::symlink_metadata(dir) {
            Ok(m) if link(&m) => return Err(Code::ErrUnsafePath.into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}
pub fn visible_projects(e: &Engine) -> Result<Vec<project::Project>> {
    let config = e.config()?;
    let hidden = config
        .extensions
        .get("hmh_desk")
        .and_then(|desk| desk["hidden_projects"].as_array());
    let mut projects = e.projects()?.projects;
    if let Some(paths) = hidden {
        projects.retain(|p| !paths.contains(&json!(p.path)));
    }
    Ok(projects)
}
pub fn project_path(e: &Engine, path: &Path) -> Result<()> {
    safe(path)?;
    if !visible_projects(e)?
        .iter()
        .any(|p| p.path == path && p.mode != project::Mode::Guest)
    {
        return Err(Code::ErrProjectMissing.into());
    }
    Ok(())
}
pub fn limited(p: &Path, max: u64) -> Result<Zeroizing<Vec<u8>>> {
    use std::io::Read;
    safe(p)?;
    let f = fs::File::open(p)?;
    let meta = f.metadata()?;
    if !meta.is_file() || meta.len() > max {
        return Err(Code::ErrUnsafePath.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(Code::ErrUnsafePath.into());
        }
    }
    let mut data = Zeroizing::new(Vec::new());
    f.take(max + 1).read_to_end(&mut data)?;
    if data.len() as u64 > max {
        return Err(Code::ErrUnsafePath.into());
    }
    Ok(data)
}
pub fn digest(b: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn git_bool(root: &Path, args: &[&str]) -> bool {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.current_dir(root)
        .args(args)
        .output()
        .is_ok_and(|out| out.status.success())
}
pub fn probe(p: &Path) -> Result<Value> {
    let slots = project::probe(p)?;
    let git = git_bool(p, &["rev-parse", "--is-inside-work-tree"]);
    let is_root = p.join(".git").exists();
    let versions: Vec<_> = ["package.json", "Cargo.toml", "VERSION"]
        .into_iter()
        .filter_map(|file| {
            version(p, Some(file)).map(|version| json!({"file":file,"version":version}))
        })
        .collect();
    Ok(
        json!({"slots":slots,"git":git,"root":is_root,"remote":git&&git_bool(p,&["remote","get-url","origin"]),"ignored":git&&git_bool(p,&["check-ignore","-q","--","uat-report/"]),"agents":p.join("AGENTS.md").exists(),"versions":versions}),
    )
}
pub fn version(p: &Path, hint: Option<&str>) -> Option<String> {
    let list = hint.map_or_else(
        || vec!["package.json", "Cargo.toml", "VERSION"],
        |h| vec![h],
    );
    list.into_iter().find_map(|name| {
        if name.contains(['\\', ':'])
            || Path::new(name)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let b = limited(&p.join(name), 1 << 20).ok()?;
        let s = std::str::from_utf8(&b).ok()?;
        let v = match Path::new(name).file_name()?.to_str()? {
            "package.json" => serde_json::from_str::<Value>(s).ok()?["version"]
                .as_str()?
                .to_owned(),
            "Cargo.toml" => s
                .parse::<toml_edit::DocumentMut>()
                .ok()?
                .get("package")?
                .get("version")?
                .as_str()?
                .to_owned(),
            _ => s.trim().to_owned(),
        };
        semver::Version::parse(v.trim_start_matches('v'))
            .ok()
            .map(|v| format!("v{v}"))
    })
}
pub fn size(dir: &Path) -> Result<u64> {
    safe(dir)?;
    let mut stack = vec![dir.to_owned()];
    let mut total = 0;
    let mut visited = 0;
    while let Some(p) = stack.pop() {
        for item in fs::read_dir(p)? {
            let item = item?;
            let meta = fs::symlink_metadata(item.path())?;
            if link(&meta) {
                continue;
            }
            visited += 1;
            if visited > 400_000 {
                return Err(Code::ErrTimeout.into());
            }
            if meta.is_dir() {
                stack.push(item.path())
            } else if meta.is_file() {
                total += meta.len()
            }
        }
    }
    Ok(total)
}
pub fn preflight(e: &Engine, path: &Path) -> Result<Value> {
    let mut report = match e.preflight(path) {
        Ok(v) => v,
        Err(err) if err.code == Code::ErrPreflight && err.params["issues"].is_array() => err.params,
        Err(err) => return Err(err),
    };
    if let Some(items) = report["issues"].as_array_mut() {
        for item in items {
            // v0.1.3 reports index/worktree candidate lines without disclosing content.
            item["candidate_lines"] = json!(
                item["line"]
                    .as_u64()
                    .filter(|line| *line > 0)
                    .into_iter()
                    .collect::<Vec<_>>()
            );
        }
    }
    Ok(report)
}
fn report_path(root: &Path, rel: &str) -> Result<PathBuf> {
    uat_path(root, rel, false)
}
pub fn uat_path(root: &Path, rel: &str, directory: bool) -> Result<PathBuf> {
    let parts: Vec<_> = rel.split('/').collect();
    if parts.len() < if directory { 2 } else { 3 }
        || parts.len() > 10
        || !matches!(parts[0], "active" | "archive")
        || parts.iter().any(|s| {
            s.is_empty()
                || s.starts_with('.')
                || s.ends_with([' ', '.'])
                || s.contains([':', '\\'])
                || s.chars().any(char::is_control)
        })
    {
        return Err(Code::ErrUnsafePath.into());
    }
    let file = root.join("uat-report").join(rel);
    safe(&file)?;
    Ok(file)
}
fn format_of(p: &Path) -> Option<&'static str> {
    match p.extension()?.to_str()?.to_lowercase().as_str() {
        "md" | "txt" | "log" => Some("text"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}
pub fn reports(e: &Engine, root: &Path) -> Result<Value> {
    e.uat_status(root)?;
    report_index(root)
}
fn report_index(root: &Path) -> Result<Value> {
    let base = root.join("uat-report");
    let mut files = vec![];
    let mut buckets = std::collections::BTreeMap::new();
    // The archive operation moves the entire journey, including nested files.
    // Only issue a revision when the preview can represent the whole active tree.
    let mut active = BTreeMap::new();
    let mut complete = true;
    let mut count = 0;
    for area in ["active", "archive"] {
        let mut dirs = vec![base.join(area)];
        while let Some(dir) = dirs.pop() {
            safe(&dir)?;
            if !dir.is_dir() {
                continue;
            }
            for item in fs::read_dir(dir)? {
                let p = item?.path();
                count += 1;
                if count > 2500 {
                    return Err(Code::ErrBudget.into());
                }
                let rel = p
                    .strip_prefix(&base)
                    .map_err(|_| Code::ErrUnsafePath)?
                    .to_string_lossy()
                    .replace('\\', "/");
                let meta = fs::symlink_metadata(&p)?;
                if link(&meta)
                    || !(meta.is_dir() || meta.is_file())
                    || (meta.is_dir() && rel.split('/').count() >= 10)
                    || uat_path(root, &rel, meta.is_dir()).is_err()
                {
                    if area == "active" {
                        complete = false;
                    }
                    continue;
                }
                if area == "active" {
                    active.insert(rel.clone(), (meta.is_dir(), meta.len(), meta.modified()?));
                }
                if meta.is_dir() {
                    if rel.split('/').count() == 2 {
                        buckets.insert(rel.clone(), json!({"path":rel,"name":p.file_name().and_then(|name|name.to_str()).unwrap_or_default(),"area":area,"bytes":0,"time":meta.modified().ok().and_then(|time|time.duration_since(std::time::UNIX_EPOCH).ok()).map(|time|time.as_secs()).unwrap_or(0),"reports":0,"screenshots":0,"other":0}));
                    }
                    dirs.push(p);
                    continue;
                }
                if meta.is_file() {
                    let kind = format_of(&p).unwrap_or("other");
                    let time = meta
                        .modified()
                        .ok()
                        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|value| value.as_secs())
                        .unwrap_or(0);
                    let bucket = rel.split('/').take(2).collect::<Vec<_>>().join("/");
                    if let Some(summary) = buckets.get_mut(&bucket) {
                        summary["bytes"] =
                            json!(summary["bytes"].as_u64().unwrap_or(0) + meta.len());
                        summary["time"] = json!(summary["time"].as_u64().unwrap_or(0).max(time));
                        let count = if kind == "text" {
                            "reports"
                        } else if kind.starts_with("image/") {
                            "screenshots"
                        } else {
                            "other"
                        };
                        summary[count] = json!(summary[count].as_u64().unwrap_or(0) + 1);
                    }
                    files.push(json!({"path":rel,"kind":kind,"bytes":meta.len(),"time":time}));
                }
            }
        }
    }
    files.sort_by_key(|file| {
        let name = file["path"].as_str().unwrap_or_default();
        (
            !name
                .rsplit('/')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("report.md")),
            name.to_lowercase(),
        )
    });
    let mut buckets = buckets.into_values().collect::<Vec<_>>();
    buckets.sort_by_key(|bucket| {
        (
            std::cmp::Reverse(bucket["time"].as_u64()),
            bucket["name"].as_str().unwrap_or_default().to_lowercase(),
        )
    });
    let archive_revision = if complete {
        Some(digest(serde_json::to_vec(&active)?))
    } else {
        None
    };
    Ok(json!({"files":files,"buckets":buckets,"archive_revision":archive_revision}))
}
pub fn archive(
    e: &Engine,
    root: &Path,
    journey: &str,
    keyword: &str,
    expected: &str,
) -> Result<Value> {
    if report_index(root)?["archive_revision"].as_str() != Some(expected) {
        return Err(Code::ErrDriftConflict.with(json!({"reason":"ARCHIVE_CHANGED"})));
    }
    e.uat_archive(root, Some(journey), keyword)
}
fn redact(e: &Engine, root: &Path, rel: &str) -> Result<Value> {
    let p = report_path(root, rel)?;
    if !rel.starts_with("active/") || format_of(&p) != Some("text") {
        return Err(Code::ErrUnsafePath.into());
    }
    limited(&p, 2 << 20)?;
    e.uat_redact(root, &p)?;
    Ok(json!(digest(limited(&p, 2 << 20)?.as_slice())))
}
fn read_report(e: &Engine, root: &Path, rel: &str, proof: Option<&str>) -> Result<Value> {
    e.uat_status(root)?;
    let p = report_path(root, rel)?;
    let kind = format_of(&p).ok_or(Code::ErrUnsafePath)?;
    let b = limited(&p, if kind == "text" { 2 << 20 } else { 8 << 20 })?;
    if kind == "text" {
        if rel.starts_with("active/") && proof != Some(digest(b.as_slice()).as_str()) {
            return Err(Code::ErrRedaction.into());
        }
        let s = std::str::from_utf8(&b).map_err(|_| Code::ErrRedaction)?;
        let bad=regex_lite::Regex::new(r"(?i)(?:BEGIN .*PRIVATE KEY|gh[pousr]_|github_pat_|AKIA|sk-[a-z0-9]{10}|bearer\s+\w+|(?:password|secret|pat|token|cookie|api[_-]?key)\s*[:=]\s*[^\s\[])").map_err(|_|Code::ErrConfig)?;
        if bad.is_match(s) {
            return Err(Code::ErrRedaction.into());
        }
        return Ok(json!(s));
    }
    if !match kind {
        "image/png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => b.starts_with(&[255, 216, 255]),
        "image/webp" => b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"),
        _ => false,
    } {
        return Err(Code::ErrRedaction.into());
    }
    Ok(json!(format!(
        "data:{kind};base64,{}",
        STANDARD.encode(b.as_slice())
    )))
}
pub fn thumbnail(e: &Engine, root: &Path, rel: &str) -> Result<Value> {
    let path = report_path(root, rel)?;
    if !format_of(&path).is_some_and(|format| format.starts_with("image/")) {
        return Err(Code::ErrUnsafePath.into());
    }
    read_report(e, root, rel, None)
}
pub fn open_uat_file(e: &Engine, app: &tauri::AppHandle, root: &Path, rel: &str) -> Result<Value> {
    let (path, active) = prepare_uat_file(e, root, rel)?;
    safe(&path)?;
    crate::native::open_file(app, &path)?;
    Ok(json!({"redacted":active,"opened":true}))
}
fn prepare_uat_file(e: &Engine, root: &Path, rel: &str) -> Result<(PathBuf, bool)> {
    let path = report_path(root, rel)?;
    let kind = format_of(&path).ok_or(Code::ErrUnsupported)?;
    let active = rel.starts_with("active/") && kind == "text";
    let proof = if active {
        Some(redact(e, root, rel)?)
    } else {
        None
    };
    // Validation stays native. Neither report text nor redaction proofs cross IPC.
    read_report(e, root, rel, proof.as_ref().and_then(Value::as_str))?;
    Ok((path, active))
}
pub fn eject(e: &Engine, p: &Path, keys: bool, archives: bool) -> Result<Value> {
    let list = if keys || archives {
        e.uat_status(p)?
    } else {
        vec![]
    };
    let folder = p.join("uat-report/archive");
    if archives {
        safe(&folder)?;
    }
    let result = e.project_eject(p)?;
    let mut failed = vec![];
    if keys {
        for s in list {
            if let Err(err) = e.uat_remove(p, &s.key) {
                failed.push(err.code)
            }
        }
    }
    if archives && folder.exists() && trash::delete(folder).is_err() {
        failed.push(Code::ErrIo)
    }
    Ok(json!({"result":result,"cleanup_errors":failed}))
}
pub fn vault(e: &Engine, p: &Path) -> Result<Value> {
    let mut status = key_status(e, p)?;
    status["repo_id"] = json!(uat::repo_id(p)?);
    status["initialized"] = json!(
        p.join("uat-report/active").is_dir()
            && p.join("uat-report/uat-vault.cmd").is_file()
            && p.join("uat-report/uat-vault.sh").is_file()
    );
    Ok(status)
}
pub fn uat_summary(e: &Engine, path: &Path, vault: &Value) -> Value {
    let keys = vault["keys"].as_array().map_or(0, |items| {
        items.iter().filter(|k| k["status"] != "ready").count()
    });
    let requests = e.uat_authorizations(path, None);
    let approvals = requests.as_ref().map_or(0, |items| {
        items
            .iter()
            .filter(|a| a.state == uat::AuthorizationState::Pending)
            .count()
    });
    let index = if vault["error"].is_object() {
        Ok(Value::Null)
    } else {
        report_index(path)
    };
    let buckets = index.as_ref().ok().and_then(|v| v["buckets"].as_array());
    let active = buckets.map_or(0, |items| {
        items.iter().filter(|b| b["area"] == "active").count()
    });
    let latest = buckets.and_then(|items| items.first());
    let state = if vault["error"].is_object() || requests.is_err() || index.is_err() {
        "error"
    } else if let Some(bucket) = latest {
        if bucket["area"] == "active" {
            "live"
        } else {
            "archived"
        }
    } else if vault["initialized"] == true {
        "ready"
    } else {
        "unchecked"
    };
    json!({"active_journeys":active,"pending_keys":keys,"pending_authorizations":approvals,
           "state":state,"latest":latest.and_then(|b|b["time"].as_u64()).unwrap_or_default()})
}
fn requests(p: &Path) -> Result<BTreeMap<String, uat::Request>> {
    let schema = p.join("uat-report/uat-secrets.schema.json");
    safe(&schema)?;
    match fs::symlink_metadata(&schema) {
        Ok(_) => {
            let mut fields: BTreeMap<String, uat::Request> =
                serde_json::from_slice(&limited(&schema, 2 << 20)?)?;
            for field in fields.values_mut() {
                field.origin = field
                    .origin
                    .as_deref()
                    .map(uat::normalize_origin)
                    .transpose()?;
            }
            Ok(fields)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(err) => Err(err.into()),
    }
}
pub fn check_request(p: &Path, key: &str, expected: Option<&uat::Request>) -> Result<()> {
    if requests(p)?.get(key) != expected {
        return Err(Code::ErrDriftConflict.into());
    }
    Ok(())
}
pub fn key_status(e: &Engine, p: &Path) -> Result<Value> {
    safe(p)?;
    let fields = requests(p)?;
    let (keys, error) = match e.uat_status(p) {
        Ok(s) => (json!(s), None),
        Err(err) if err.params["keys"].is_array() => (err.params["keys"].clone(), Some(err)),
        Err(err) => return Err(err),
    };
    if requests(p)? != fields {
        return Err(Code::ErrDriftConflict.into());
    }
    let mut keys = keys;
    if let Some(items) = keys.as_array_mut() {
        if items.len() != fields.len() {
            return Err(Code::ErrDriftConflict.into());
        }
        for item in items {
            let request = item["key"]
                .as_str()
                .and_then(|key| fields.get(key))
                .ok_or(Code::ErrDriftConflict)?;
            if item["desc"] != request.desc {
                return Err(Code::ErrDriftConflict.into());
            }
            item["type"] = json!(request.kind);
            item["origin"] = json!(request.origin);
        }
    }
    Ok(json!({"keys":keys,"error":error}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_traversal_and_devices() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            "active/../s.txt",
            "archive/q/../../secret",
            "other/q/x",
            "active/a/b:foo",
            "active/a/b\\foo",
            "/a/b",
            "archive/x/.git",
        ] {
            assert!(report_path(d.path(), p).is_err())
        }
        assert!(report_path(d.path(), "archive/a/report.md").is_ok())
    }
    #[test]
    fn no_implicit_grant() {
        let d = tempfile::tempdir().unwrap();
        assert!(Granted::default().check("project", d.path()).is_err());
        assert!(project_path(&Engine::new(d.path().into()), d.path()).is_err())
    }
    fn archive_fixture() -> (tempfile::TempDir, Engine, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let engine = Engine::new(temp.path().into());
        let project = engine.home.join("project");
        fs::create_dir_all(&project).unwrap();
        crate::project_store::git(&project, &["init", "-q", "--template="]).unwrap();
        fs::write(project.join(".gitignore"), "/uat-report/\n").unwrap();
        engine.uat_init(&project, Some("journey")).unwrap();
        (temp, engine, project)
    }
    #[test]
    fn request_metadata_is_normalized_and_stale_reviews_are_rejected() {
        let (_temp, engine, project) = archive_fixture();
        let mut field = uat::Request {
            kind: uat::Kind::Password,
            origin: Some("https://example.test/sign-in".into()),
            desc: "Sign in".into(),
        };
        engine
            .uat_request(&project, "ACCOUNT", field.clone())
            .unwrap();
        let keys = key_status(&engine, &project).unwrap();
        assert_eq!(
            keys["keys"][0],
            json!({
                "key":"ACCOUNT", "desc":"Sign in", "status":"missing",
                "type":"password","origin":"https://example.test"
            })
        );
        field.origin = Some("https://example.test".into());
        check_request(&project, "ACCOUNT", Some(&field)).unwrap();
        assert!(check_request(&project, "ACCOUNT", None).is_err());
        let changed = uat::Request {
            kind: uat::Kind::Token,
            ..field.clone()
        };
        engine.uat_request(&project, "ACCOUNT", changed).unwrap();
        assert_eq!(
            check_request(&project, "ACCOUNT", Some(&field))
                .unwrap_err()
                .code,
            Code::ErrDriftConflict
        );
    }
    #[test]
    fn archive_requires_complete_current_manifest() {
        let (_temp, engine, project) = archive_fixture();
        let journey = project.join("uat-report/active/journey");
        let index = report_index(&project).unwrap();
        let old = index["archive_revision"].as_str().unwrap();
        fs::write(journey.join("report.md"), "# Example\n").unwrap();
        assert_eq!(
            archive(&engine, &project, "journey", "checkout", old)
                .unwrap_err()
                .code,
            Code::ErrDriftConflict
        );
        assert!(journey.is_dir());
        fs::write(journey.join(".hidden"), "hidden").unwrap();
        assert!(report_index(&project).unwrap()["archive_revision"].is_null());
        fs::remove_file(journey.join(".hidden")).unwrap();
        let next = report_index(&project).unwrap();
        archive(
            &engine,
            &project,
            "journey",
            "checkout",
            next["archive_revision"].as_str().unwrap(),
        )
        .unwrap();
        assert!(!journey.exists());
    }
    #[test]
    fn archive_index_groups_types_and_retains_empty_buckets() {
        let (_temp, engine, project) = archive_fixture();
        let journey = project.join("uat-report/active/journey");
        fs::write(journey.join("report.md"), "# Synthetic report").unwrap();
        fs::write(journey.join("image.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(journey.join("notes.json"), "{}").unwrap();
        fs::create_dir_all(project.join("uat-report/archive/empty")).unwrap();
        let index = reports(&engine, &project).unwrap();
        let buckets = index["buckets"].as_array().unwrap();
        let bucket = buckets
            .iter()
            .find(|bucket| bucket["path"] == "active/journey")
            .unwrap();
        assert_eq!(bucket["reports"], 1);
        assert_eq!(bucket["screenshots"], 1);
        assert_eq!(bucket["other"], 1);
        assert!(bucket["bytes"].as_u64().unwrap() > 0);
        assert!(
            buckets
                .iter()
                .any(|bucket| bucket["path"] == "archive/empty" && bucket["bytes"] == 0)
        );
        assert_eq!(index["files"][0]["path"], "active/journey/report.md");
    }
    #[test]
    fn native_open_preparation_blocks_unsafe_types_and_failed_redaction() {
        let (_temp, engine, project) = archive_fixture();
        let journey = project.join("uat-report/active/journey");
        fs::write(journey.join("report.md"), [0xff, 0xfe, 0x01]).unwrap();
        assert!(prepare_uat_file(&engine, &project, "active/journey/report.md").is_err());
        fs::write(journey.join("program.exe"), "synthetic non-executable").unwrap();
        assert!(prepare_uat_file(&engine, &project, "active/journey/program.exe").is_err());
        assert!(uat_path(&project, "active/journey/../../outside.md", false).is_err());
        assert!(uat_path(&project, "archive/../outside.md", true).is_err());
        assert!(uat_path(&project, "active/journey", true).is_ok());
        assert!(uat_path(&project, "active/journey", false).is_err());
        fs::write(journey.join("report.md"), "# Synthetic report\n").unwrap();
        assert!(
            prepare_uat_file(&engine, &project, "active/journey/report.md")
                .unwrap()
                .1
        );
    }
}
