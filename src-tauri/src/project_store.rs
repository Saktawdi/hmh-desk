use crate::access::{digest, limited, safe};
use hmh_core::{
    Code, Engine, Result,
    project::{Mode, Project},
};

use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

pub fn revision(project: &Project) -> Result<String> {
    Ok(digest(serde_json::to_vec(project)?))
}

fn lock(e: &Engine) -> Result<File> {
    safe(&e.data)?;
    fs::create_dir_all(&e.data)?;
    let path = e.data.join(".lock");
    safe(&path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let start = Instant::now();
    let mut delay = Duration::from_millis(10);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {
                let left = Duration::from_millis(300).saturating_sub(start.elapsed());
                if left.is_zero() {
                    return Err(Code::ErrConflict.into());
                }
                std::thread::sleep(delay.min(left));
                delay = (delay * 2).min(Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::Error(err)) => return Err(err.into()),
        }
    }
}

fn before(path: &Path) -> Result<Option<Vec<u8>>> {
    safe(path)?;
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(Some(limited(path, 8 << 20)?.to_vec())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn atomic(path: &Path, expected: Option<&[u8]>, bytes: &[u8]) -> Result<()> {
    safe(path)?;
    let parent = path.parent().ok_or(Code::ErrUnsafePath)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if before(path)?.as_deref() != expected {
        return Err(Code::ErrDriftConflict.into());
    }
    if expected.is_some() {
        temp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
        temp.persist(path).map_err(|err| err.error)?;
    } else {
        temp.persist_noclobber(path).map_err(|err| err.error)?;
    }
    Ok(())
}

pub fn git(path: &Path, args: &[&str]) -> Result<Vec<u8>> {
    safe(path)?;
    let mut command = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let out = command.current_dir(path).args(args).output()?;
    if !out.status.success() {
        return Err(Code::ErrGit.with(json!({"exit":out.status.code()})));
    }
    Ok(out.stdout)
}

// Scope the shared lock to the validated edit. Core's uat_status takes the
// same lock, so it must run after this function has released the file handle.
fn write_ignore(e: &Engine, path: &Path, fallback: bool) -> Result<bool> {
    let _lock = lock(e)?;
    let project = e
        .projects()?
        .projects
        .into_iter()
        .find(|project| project.path == path)
        .ok_or(Code::ErrProjectMissing)?;
    if project.mode == Mode::Guest {
        return Err(Code::ErrReadOnly.into());
    }
    if !git(
        path,
        &["--literal-pathspecs", "ls-files", "-z", "--", "uat-report"],
    )?
    .is_empty()
    {
        return Err(Code::ErrUatTracked.into());
    }
    let local = project.mode == Mode::LocalOnly;
    if fallback && !local {
        return Err(Code::ErrDriftConflict.into());
    }
    let target = if local && !fallback {
        let raw = git(path, &["rev-parse", "--git-path", "info/exclude"])?;
        let rel = std::str::from_utf8(&raw)
            .map_err(|_| Code::ErrGit)?
            .trim_end();
        path.join(rel)
    } else {
        path.join(".gitignore")
    };
    let target: PathBuf = std::path::absolute(target)?;
    append_ignore(&target)?;
    Ok(local)
}

pub fn ignore_uat(e: &Engine, path: &Path) -> Result<Value> {
    let local = write_ignore(e, path, false)?;
    let mut fallback = false;
    let mut status = e.uat_status(path);
    if local
        && status
            .as_ref()
            .is_err_and(|error| error.code == Code::ErrUatNotGitignored)
    {
        write_ignore(e, path, true)?;
        fallback = true;
        status = e.uat_status(path);
    }
    if let Err(error) = status
        && matches!(
            error.code,
            Code::ErrUatNotGitignored | Code::ErrConflict | Code::ErrUatTracked
        )
    {
        return Err(error);
    }
    Ok(
        json!({"target":if local && !fallback {".git/info/exclude"} else {".gitignore"},"local_only":local && !fallback,"fallback":fallback}),
    )
}

fn append_ignore(target: &Path) -> Result<()> {
    let old = before(target)?;
    let text =
        std::str::from_utf8(old.as_deref().unwrap_or_default()).map_err(|_| Code::ErrConfig)?;
    // Append after any narrower or negating rule so the whole directory is covered.
    if text.lines().last().map(str::trim) != Some("/uat-report/") {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut next = text.to_owned();
        if !next.is_empty() && !next.ends_with('\n') {
            next.push_str(newline);
        }
        next.push_str("/uat-report/");
        next.push_str(newline);
        atomic(target, old.as_deref(), next.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hmh_core::project::{Stage, Update};

    pub(crate) fn fixture() -> (tempfile::TempDir, Engine, PathBuf, Project) {
        let temp = tempfile::tempdir().unwrap();
        let engine = Engine::new(temp.path().into());
        // Windows runners may expose a short path alias for the temporary directory.
        let path = engine.home.join("project");
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q", "--template="]).unwrap();
        let project: Project = serde_json::from_value(json!({
            "path":path,"mode":"existing","stage":"MVP","source_id":"test",
            "baseline_commit":"abc","slots":{},"version_ssot":null,"managed":{},"future":42
        }))
        .unwrap();
        fs::create_dir_all(&engine.data).unwrap();
        // Test fixture only. Production registry mutations belong to Engine.
        fs::write(
            engine.data.join("projects.json"),
            serde_json::to_vec(&json!({"projects":[project],"future_registry":7})).unwrap(),
        )
        .unwrap();
        (temp, engine, path, project)
    }

    #[test]
    fn hiding_is_reversible_without_modifying_registry_or_project() {
        let (_temp, engine, path, _) = fixture();
        let registry = engine.data.join("projects.json");
        let before = fs::read(&registry).unwrap();
        let set_hidden = |hidden: bool| {
            engine.update_config(|cfg| {
                let paths = if hidden { vec![path.clone()] } else { vec![] };
                cfg.extensions
                    .insert("hmh_desk".into(), json!({"hidden_projects":paths}));
                Ok(())
            })
        };
        set_hidden(true).unwrap();
        assert!(crate::access::visible_projects(&engine).unwrap().is_empty());
        assert!(crate::access::project_path(&engine, &path).is_err());
        set_hidden(false).unwrap();
        crate::access::project_path(&engine, &path).unwrap();
        assert_eq!(fs::read(registry).unwrap(), before);
        assert!(path.join(".git").is_dir());
    }
    #[test]
    fn editing_preserves_schema_and_rejects_stale_revision() {
        let (_temp, engine, path, project) = fixture();
        let patch = Update {
            mode: Some(Mode::LocalOnly),
            stage: Some(Stage::Production),
            version_ssot: Some("package.json".into()),
            expected: Some(project.clone()),
            ..Default::default()
        };
        let changed = engine.project_update(&path, patch.clone()).unwrap();
        assert_ne!(revision(&changed).unwrap(), revision(&project).unwrap());
        assert_eq!(
            engine.project_update(&path, patch).unwrap_err().code,
            Code::ErrDriftConflict
        );
        let registry = engine.projects().unwrap();
        assert_eq!(registry.extensions["future_registry"], 7);
        assert_eq!(registry.projects[0].extensions["future"], 42);
        assert_eq!(registry.projects[0].stage, Stage::Production);
    }

    #[test]
    fn shared_lock_and_atomic_preconditions_block_conflicting_writes() {
        let (_temp, engine, _path, _) = fixture();
        let _guard = lock(&engine).unwrap();
        assert_eq!(lock(&engine).unwrap_err().code, Code::ErrConflict);
        drop(_guard);
        // A surviving sidecar is normal. Once released, core can lock it again.
        assert!(engine.data.join(".lock").is_file());
        engine.update_config(|_| Ok(())).unwrap();
        let file = engine.home.join(".gitignore");
        fs::write(&file, b"existing").unwrap();
        let original = fs::read(&file).unwrap();
        assert!(atomic(&file, Some(b"stale"), b"overwrite").is_err());
        assert_eq!(fs::read(file).unwrap(), original);
    }

    #[test]
    fn ignore_repair_is_idempotent_and_never_untracks_evidence() {
        let (_temp, engine, path, project) = fixture();
        ignore_uat(&engine, &path).unwrap();
        ignore_uat(&engine, &path).unwrap();
        assert_eq!(
            fs::read_to_string(path.join(".gitignore")).unwrap(),
            "/uat-report/\n"
        );
        engine
            .project_update(
                &path,
                Update {
                    mode: Some(Mode::LocalOnly),
                    expected: Some(project),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(ignore_uat(&engine, &path).unwrap()["local_only"], true);
        fs::remove_file(path.join(".gitignore")).unwrap();
        engine.uat_init(&path, None).unwrap();
        assert!(path.join("uat-report/active").is_dir());
        fs::write(path.join(".gitignore"), "!/uat-report/\n").unwrap();
        assert_eq!(ignore_uat(&engine, &path).unwrap()["fallback"], true);
        fs::create_dir_all(path.join("uat-report")).unwrap();
        fs::write(path.join("uat-report/probe.txt"), "synthetic evidence").unwrap();
        git(&path, &["add", "-f", "--", "uat-report/probe.txt"]).unwrap();
        assert_eq!(
            ignore_uat(&engine, &path).unwrap_err().code,
            Code::ErrUatTracked
        );
    }
}
