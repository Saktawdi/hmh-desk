use crate::{
    access::{self, Granted, project_path},
    audit, cli, mcp, native, project_store,
};
use hmh_core::{
    Code, Engine, Result,
    flywheel::Options,
    host::Host,
    project::{self, Init},
    registry::{Language, Theme},
    source::{Auth, SKILLS, Source},
    uat,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

async fn task<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| Code::ErrIo)?
}
fn val(t: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(t)?)
}
macro_rules! ipc {
    ($name:ident, $write:literal, |$e:ident, $app:ident $(, $arg:ident:$ty:ty)*| $body:block) => {
        #[tauri::command(rename_all = "snake_case")]
        pub async fn $name($app: AppHandle, $($arg: $ty),*) -> Result<Value> {
            task(move || audit::call(stringify!($name), $write, move || {
                let $e = crate::engine(&$app)?;
                let response = $body;
                response
            })).await
        }
    };
}
macro_rules! project_ipc {($name:ident,$write:literal,|$e:ident,$p:ident $(,$arg:ident:$ty:ty)*|$body:block)=>{
 ipc!($name,$write,|$e,app,$p:PathBuf $(,$arg:$ty)*|{project_path(&$e,&$p)?;let response=$body;response});};}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEdit {
    mode: project::Mode,
    stage: project::Stage,
    version_ssot: Option<String>,
}
fn desk(e: &Engine) -> Result<Value> {
    let c = e.config()?;
    let prefs = c.extensions.get("hmh_desk").cloned().unwrap_or(json!({}));
    let follow = crate::follow_language(e, &c);
    Ok(
        json!({"sources":c.sources,"active_source":c.active_source,"language":c.language,"theme":c.theme,"shortcuts":{"panel":c.shortcuts.get("panel"),"tray":c.shortcuts.get("tray")},"custom_hosts":c.custom_hosts,"prefs":prefs,"follow_language":follow,"accent":native::accent(),"version":env!("CARGO_PKG_VERSION")}),
    )
}
fn guest_row(e: &Engine, path: &Path) -> Result<Value> {
    let config = e.config()?;
    let desk = &config
        .extensions
        .get("hmh_desk")
        .cloned()
        .unwrap_or(json!({}));
    if !desk["guests"]
        .as_array()
        .is_some_and(|items| items.contains(&json!(path)))
    {
        return Err(Code::ErrProjectMissing.into());
    }
    let prefs = &desk["guest_preferences"][path.to_string_lossy().as_ref()];
    let stage = prefs["stage"].as_str().unwrap_or("MVP");
    let ssot = prefs["version_ssot"].as_str();
    let revision = access::digest(serde_json::to_vec(&json!([path, stage, ssot]))?);
    Ok(
        json!({"path":path,"mode":"guest","stage":stage,"version_ssot":ssot,"version":access::version(path,ssot),"edit_revision":format!("guest-{revision}"),"files":[],"exclusions":[]}),
    )
}
fn project_grant(e: &Engine, app: &AppHandle, path: &Path) -> Result<()> {
    if guest_row(e, path).is_ok() {
        access::safe(path)
    } else {
        app.state::<Granted>().check("project", path)
    }
}
ipc!(config, false, |e, app| {
    audit::phase("config_begin");
    let mut cfg = desk(&e).inspect_err(|_| audit::startup_error("config_failed", "ERR_CONFIG"))?;
    cfg["signed"] = json!(
        app.config()
            .plugins
            .0
            .get("updater")
            .and_then(|u| u["pubkey"].as_str())
            .is_some_and(|v| !v.trim().is_empty())
    );
    cfg["hotkey_error"] = json!(native::hotkey_error());
    audit::phase("config_done");
    Ok(cfg)
});
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Prefs {
    theme: Option<Theme>,
    language: Option<Language>,
    follow_language: Option<bool>,
    system_accent: Option<bool>,
    collapsed: Option<bool>,
    list: Option<bool>,
    by_mode: Option<bool>,
    board_view: Option<BoardView>,
    workflow: Option<WorkflowMove>,
    panel: Option<String>,
    tray: Option<String>,
    copy: Option<(String, bool)>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum BoardView {
    Health,
    Mode,
    Workflow,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum WorkflowState {
    Todo,
    Doing,
    Review,
    Complete,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkflowMove {
    path: PathBuf,
    state: WorkflowState,
}
fn save(e: &Engine, p: &Prefs) -> Result<()> {
    if let Some(change) = &p.workflow {
        let registered = access::visible_projects(e)?
            .iter()
            .any(|project| project.path == change.path);
        if !registered && guest_row(e, &change.path).is_err() {
            return Err(Code::ErrProjectMissing.into());
        }
    }
    let first = !e.data.join("config.json").exists();
    e.update_config(|c| {
        if let Some(v) = p.theme {
            c.theme = v
        }
        if let Some(v) = p.language {
            c.language = v
        }
        let ext = c.extensions.entry("hmh_desk".into()).or_insert(json!({}));
        if !ext.is_object() {
            return Err(Code::ErrConfig.into());
        }
        for (k, v) in [
            (
                "follow_language",
                p.follow_language.or(first.then_some(true)),
            ),
            ("system_accent", p.system_accent),
            ("collapsed", p.collapsed),
            ("list", p.list),
            ("by_mode", p.by_mode),
        ] {
            if let Some(v) = v {
                ext[k] = json!(v)
            }
        }
        if let Some(view) = &p.board_view {
            ext["board_view"] = json!(view);
        }
        if let Some(change) = &p.workflow {
            let states = ext
                .as_object_mut()
                .ok_or(Code::ErrConfig)?
                .entry("workflow")
                .or_insert(json!({}))
                .as_object_mut()
                .ok_or(Code::ErrConfig)?;
            states.insert(
                change.path.to_string_lossy().into_owned(),
                json!(change.state),
            );
        }
        if let Some((k, b)) = &p.copy {
            if !e.hosts()?.contains_key(k) {
                return Err(Code::ErrHostUnknown.into());
            }
            ext["copy"][k] = json!(b);
        }
        for (k, s) in [("panel", &p.panel), ("tray", &p.tray)] {
            if let Some(s) = s {
                if s.is_empty() {
                    c.shortcuts.remove(k);
                } else {
                    c.shortcuts.insert(k.into(), s.clone());
                }
            }
        }
        Ok(())
    })
}
ipc!(update_config, true, |e, app, patch: Prefs| {
    if patch.tray.is_some() || patch.panel.is_some() {
        let c = e.config()?;
        let (panel, tray) = (
            patch
                .panel
                .as_deref()
                .or_else(|| c.shortcuts.get("panel").map(String::as_str))
                .unwrap_or("CommandOrControl+K"),
            patch
                .tray
                .as_deref()
                .or_else(|| c.shortcuts.get("tray").map(String::as_str))
                .unwrap_or(""),
        );
        let old = c.shortcuts.get("tray").map_or("", String::as_str);
        native::shortcuts(&app, panel, tray, old, false)?;
        if let Err(err) = save(&e, &patch) {
            let _ = native::shortcuts(&app, panel, old, tray, false);
            return Err(err);
        }
    } else {
        save(&e, &patch)?
    }
    if let Some(theme) = patch.theme {
        native::refresh_theme(&app, theme);
    }
    desk(&e)
});
ipc!(
    shortcut_check,
    false,
    |e, app, panel: String, tray: String| {
        let c = e.config()?;
        native::shortcuts(
            &app,
            &panel,
            &tray,
            c.shortcuts.get("tray").map_or("", String::as_str),
            true,
        )?;
        Ok(Value::Null)
    }
);
ipc!(pick_folder, false, |e, app, purpose: String| {
    if !matches!(
        purpose.as_str(),
        "project" | "source" | "checkout" | "host" | "cache"
    ) {
        return Err(Code::ErrArguments.into());
    }
    let Some(file) = app.dialog().file().blocking_pick_folder() else {
        return Ok(Value::Null);
    };
    let path = dunce::canonicalize(file.into_path().map_err(|_| Code::ErrUnsafePath)?)?;
    access::safe(&path)?;
    if path.starts_with(&e.data) || path == e.home || path.parent().is_none() {
        return Err(Code::ErrUnsafePath.into());
    }
    app.state::<Granted>()
        .0
        .lock()
        .map_err(|_| Code::ErrConflict)?
        .insert((purpose, path.clone()));
    val(path)
});
fn project_row(e: &Engine, p: &project::Project) -> Result<Value> {
    let path = &p.path;
    let mut row = json!({"path":path,"mode":p.mode,"stage":p.stage,"source_id":p.source_id,"files":p.managed.keys().collect::<Vec<_>>(),"slots":p.slots,"exclusions":p.exclusions,"version_ssot":p.version_ssot,"edit_revision":project_store::revision(p)?,"needs_sync":false});
    if access::safe(path).is_ok() && path.is_dir() {
        row["version"] = json!(access::version(path, p.version_ssot.as_deref()));
        row["budget"] = json!(project::instruction_budget(path, path, 32768, &[]).ok());
        match e.project_status(path, false) {
            Ok(status) => row["status"] = status,
            Err(err) => row["error"] = json!(err),
        }
        row["needs_sync"] =
            json!(
                row["status"]["files"]
                    .as_array()
                    .is_some_and(|files| files.iter().any(|file| file["path"] == "AGENTS.md"
                        && matches!(
                            file["state"].as_str(),
                            Some("DRIFT_BEHIND" | "DRIFT_CONFLICT" | "DRIFT_MISSING")
                        )))
            );
        if p.mode != project::Mode::Guest {
            let vault = access::vault(e, path).unwrap_or_else(|err| json!({"error":err,"keys":[]}));
            row["uat_summary"] = access::uat_summary(e, path, &vault);
            row["vault"] = vault;
        }
    } else {
        row["error"] = json!(hmh_core::Error::from(Code::ErrUnsafePath))
    }
    Ok(row)
}

ipc!(projects, false, |e, app| {
    audit::phase("projects_begin");
    let projects = access::visible_projects(&e)?;
    let mut rows = Vec::with_capacity(projects.len());
    // Project checks spawn several Git processes. Use at most two lanes on
    // this blocking task and retain registry order, including per-row errors.
    for pair in projects.chunks(2) {
        if let [first, second] = pair {
            std::thread::scope(|scope| -> Result<()> {
                let other = scope.spawn(|| project_row(&e, second));
                let row = project_row(&e, first);
                let next = other.join().map_err(|_| Code::ErrIo)?;
                rows.push(row?);
                rows.push(next?);
                Ok(())
            })?;
        } else {
            rows.push(project_row(&e, &pair[0])?);
        }
    }
    if let Some(guests) = e
        .config()?
        .extensions
        .get("hmh_desk")
        .and_then(|v| v["guests"].as_array())
    {
        for path in guests.iter().filter_map(Value::as_str) {
            if !rows.iter().any(|v| v["path"] == path) {
                rows.push(guest_row(&e, Path::new(path))?)
            }
        }
    }
    audit::phase("projects_done");
    Ok(json!(rows))
});
fn project_probe_state(e: &Engine, path: &Path) -> Result<Value> {
    let mut probe = access::probe(path)?;
    if e.config()?
        .extensions
        .get("hmh_desk")
        .and_then(|v| v["hidden_projects"].as_array())
        .is_some_and(|paths| paths.contains(&json!(path)))
        && let Some(project) = e.projects()?.projects.into_iter().find(|p| p.path == path)
    {
        probe["restore_revision"] = json!(project_store::revision(&project)?);
    }
    Ok(probe)
}
ipc!(project_probe, false, |e, app, path: PathBuf| {
    project_grant(&e, &app, &path)?;
    project_probe_state(&e, &path)
});
ipc!(project_init, true, |e,
                          app,
                          path: PathBuf,
                          opt: Init,
                          probe: Value| {
    project_grant(&e, &app, &path)?;
    if project_probe_state(&e, &path)? != probe {
        return Err(Code::ErrConflict.into());
    }
    if let Some(expected) = probe["restore_revision"].as_str() {
        e.update_config(|config| {
            let project = e
                .projects()?
                .projects
                .into_iter()
                .find(|p| p.path == path)
                .ok_or(Code::ErrProjectMissing)?;
            if project_store::revision(&project)? != expected {
                return Err(Code::ErrConflict.into());
            }
            let paths = config
                .extensions
                .get_mut("hmh_desk")
                .and_then(|desk| desk["hidden_projects"].as_array_mut())
                .ok_or(Code::ErrConflict)?;
            paths.retain(|entry| entry != &json!(path));
            Ok(())
        })?;
        let _ = app.emit("desk-changed", ());
        return Ok(json!({"restored":true}));
    }
    let mut opt = opt;
    if opt.version_ssot.is_none() {
        opt.version_ssot = probe["versions"][0]["file"].as_str().map(str::to_owned);
    }
    let guest = opt.mode == project::Mode::Guest;
    let out = e.project_init(&path, opt)?;
    if guest {
        e.update_config(|c| {
            let ext = c.extensions.entry("hmh_desk".into()).or_insert(json!({}));
            let guests = ext
                .as_object_mut()
                .ok_or(Code::ErrConfig)?
                .entry("guests")
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or(Code::ErrConfig)?;
            if !guests.contains(&json!(path)) {
                guests.push(json!(path))
            }
            Ok(())
        })?;
    } else {
        e.update_config(|config| {
            if let Some(paths) = config
                .extensions
                .get_mut("hmh_desk")
                .and_then(|desk| desk["hidden_projects"].as_array_mut())
            {
                paths.retain(|entry| entry != &json!(path));
            }
            if let Some(guests) = config
                .extensions
                .get_mut("hmh_desk")
                .and_then(|desk| desk["guests"].as_array_mut())
            {
                guests.retain(|entry| entry != &json!(path));
            }
            Ok(())
        })?;
    }
    Ok(out)
});
ipc!(forget_guest, true, |e, app, path: PathBuf| {
    e.update_config(|c| {
        if let Some(list) = c
            .extensions
            .get_mut("hmh_desk")
            .and_then(|v| v["guests"].as_array_mut())
        {
            list.retain(|v| v != &json!(path))
        }
        Ok(())
    })?;
    Ok(Value::Null)
});
ipc!(
    project_edit,
    true,
    |e, app, path: PathBuf, expected: String, patch: ProjectEdit| {
        access::safe(&path)?;
        if let Some(ssot) = &patch.version_ssot
            && (ssot.trim().is_empty()
                || ssot.len() > 256
                || ssot.contains(['`', '\r', '\n', '\0', ':', '\\'])
                || Path::new(ssot).components().any(|part| {
                    !matches!(part, std::path::Component::Normal(_))
                        || part.as_os_str().eq_ignore_ascii_case(".git")
                }))
        {
            return Err(Code::ErrArguments.into());
        }
        if expected.starts_with("guest-") {
            if patch.mode != project::Mode::Guest {
                return Err(Code::ErrArguments.into());
            }
            e.update_config(|config| {
                let desk = config
                    .extensions
                    .get_mut("hmh_desk")
                    .ok_or(Code::ErrProjectMissing)?;
                if !desk["guests"]
                    .as_array()
                    .is_some_and(|items| items.contains(&json!(path)))
                {
                    return Err(Code::ErrProjectMissing.into());
                }
                let old = &desk["guest_preferences"][path.to_string_lossy().as_ref()];
                let actual = format!(
                    "guest-{}",
                    access::digest(serde_json::to_vec(&json!([
                        path,
                        old["stage"].as_str().unwrap_or("MVP"),
                        old["version_ssot"].as_str()
                    ]))?)
                );
                if actual != expected {
                    return Err(Code::ErrConflict.into());
                }
                if desk["guest_preferences"].is_null() {
                    desk["guest_preferences"] = json!({});
                }
                desk["guest_preferences"][path.to_string_lossy().as_ref()] =
                    json!({"stage":patch.stage,"version_ssot":patch.version_ssot});
                Ok(())
            })?;
            let _ = app.emit("desk-changed", ());
            return Ok(json!({"needs_sync":false}));
        }
        let current = access::visible_projects(&e)?
            .into_iter()
            .find(|project| project.path == path)
            .ok_or(Code::ErrProjectMissing)?;
        if project_store::revision(&current)? != expected {
            return Err(Code::ErrConflict.into());
        }
        let version_ssot = patch.version_ssot.or_else(|| {
            access::probe(&path).ok()?["versions"][0]["file"]
                .as_str()
                .map(str::to_owned)
        });
        let updated = e.project_update(
            &path,
            project::Update {
                stage: Some(patch.stage),
                mode: Some(patch.mode),
                clear_version_ssot: version_ssot.is_none(),
                version_ssot,
                expected: Some(current.clone()),
            },
        )?;
        let needs_sync = current.mode != updated.mode
            || current.stage != updated.stage
            || current.version_ssot != updated.version_ssot;
        let _ = app.emit("desk-changed", ());
        Ok(json!({
            "needs_sync":needs_sync,
            "edit_revision":project_store::revision(&updated)?
        }))
    }
);
ipc!(
    project_forget,
    true,
    |e, app, path: PathBuf, expected: String| {
        // v0.1.4 can eject managed files, but has no registry-only removal. Hide in desk preferences only.
        e.update_config(|config| {
            let p = e
                .projects()?
                .projects
                .into_iter()
                .find(|p| p.path == path)
                .ok_or(Code::ErrProjectMissing)?;
            if project_store::revision(&p)? != expected {
                return Err(Code::ErrConflict.into());
            }
            let desk = config
                .extensions
                .entry("hmh_desk".into())
                .or_insert(json!({}));
            let paths = desk
                .as_object_mut()
                .ok_or(Code::ErrConfig)?
                .entry("hidden_projects")
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or(Code::ErrConfig)?;
            if !paths.contains(&json!(path)) {
                paths.push(json!(path))
            }
            Ok(())
        })?;
        let _ = app.emit("desk-changed", ());
        Ok(Value::Null)
    }
);
project_ipc!(instruction_budget, false, |e, path| {
    val(project::instruction_budget(&path, &path, 32768, &[])?)
});
project_ipc!(project_status, false, |e, path, diff: bool| {
    e.project_status(&path, diff)
});
project_ipc!(project_upgrade, true, |e, path, preview: Value| {
    if e.project_status(&path, true)? != preview {
        return Err(Code::ErrDriftConflict.into());
    }
    e.project_upgrade(&path)
});
project_ipc!(
    project_eject,
    true,
    |e, path, keys: bool, archives: bool| { access::eject(&e, &path, keys, archives) }
);
project_ipc!(preflight, false, |e, path| { access::preflight(&e, &path) });
project_ipc!(ignore_uat, true, |e, path| {
    project_store::ignore_uat(&e, &path)
});
project_ipc!(uat_repair, true, |e, path| {
    let result = project_store::ignore_uat(&e, &path)?;
    e.uat_init(&path, None)?;
    Ok(result)
});
project_ipc!(reveal_issue, false, |e, path, file: String| {
    if file == "[REDACTED]"
        || Path::new(&file)
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(Code::ErrUnsafePath.into());
    }
    let report = access::preflight(&e, &path)?;
    if !report["issues"]
        .as_array()
        .is_some_and(|issues| issues.iter().any(|issue| issue["file"] == file))
    {
        return Err(Code::ErrConflict.into());
    }
    native::reveal(&path.join(file))?;
    Ok(Value::Null)
});
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceInput {
    id: String,
    url: String,
    auth: Option<Auth>,
    pin: Option<String>,
    writable: bool,
}
#[tauri::command]
pub async fn source_add(
    app: AppHandle,
    input: SourceInput,
    credential: Option<String>,
) -> Result<Value> {
    let credential = credential.map(Zeroizing::new);
    task(move || {
        audit::call("source_add", true, || {
            let e = crate::engine(&app)?;
            if !input.url.contains("://") && !input.url.starts_with("git@") {
                app.state::<Granted>()
                    .check("source", Path::new(&input.url))?
            }
            if credential.as_ref().is_some_and(|p| {
                [
                    &input.id,
                    &input.url,
                    input.pin.as_ref().unwrap_or(&input.id),
                ]
                .iter()
                .any(|s| s.contains(p.as_str()))
            }) {
                return Err(Code::ErrSecretInput.into());
            }
            let mut s = Source::new(input.id.clone(), input.url, input.auth, input.pin)?;
            if input.writable && !source_writable(&s) {
                return Err(Code::ErrReadOnly.into());
            }
            s.writable = input.writable;
            let first = !e.data.join("config.json").exists();
            e.source_add(s, credential)?;
            let result = e.source_test(Some(&input.id));
            if result.is_err() {
                e.source_remove(&input.id)?
            }
            let verified = result?;
            if first {
                save(
                    &e,
                    &Prefs {
                        follow_language: Some(true),
                        ..Default::default()
                    },
                )?;
            }
            val(verified)
        })
    })
    .await
}
ipc!(source_test, false, |e, app, id: String| {
    val(e.source_test(Some(&id))?)
});
ipc!(source_sync, true, |e, app, id: String| {
    val(e.source_sync(Some(&id))?)
});
ipc!(source_use, true, |e, app, id: String| {
    e.source_use(&id)?;
    Ok(Value::Null)
});
ipc!(source_remove, true, |e, app, id: String| {
    e.source_remove(&id)?;
    Ok(Value::Null)
});
fn source_writable(source: &Source) -> bool {
    source.visibility != hmh_core::source::Visibility::Public
        && !(source.kind == hmh_core::source::Kind::Local
            && Path::new(&source.url)
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".hello-my-harness")))
}
ipc!(source_edit, true, |e,
                         app,
                         id: String,
                         pin: Option<String>,
                         writable: bool| {
    let old = e.config()?.source(Some(&id))?.clone();
    if writable && !source_writable(&old) {
        return Err(Code::ErrReadOnly.into());
    }
    let mut next = old.clone();
    next.ref_pin = pin;
    next.writable = writable;
    let change = |from: &Source, to: &Source| {
        e.update_config(|c| {
            let s = c
                .sources
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or(Code::ErrSourceMissing)?;
            if s != from {
                return Err(Code::ErrConflict.into());
            }
            *s = to.clone();
            Ok(())
        })
    };
    change(&old, &next)?;
    let result = e.source_sync(Some(&id));
    if result.is_err() {
        change(&next, &old)?
    }
    val(result?)
});
ipc!(hosts, false, |e, app| { val(e.hosts()?) });
ipc!(custom_host, true, |e,
                         app,
                         id: String,
                         folder: Option<PathBuf>,
                         rule: String,
                         skills: String,
                         mcp: String| {
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || ["codex", "claude", "antigravity"].contains(&id.as_str())
    {
        return Err(Code::ErrArguments.into());
    }
    let host = if let Some(path) = folder {
        app.state::<Granted>().check("host", &path)?;
        if !path.starts_with(&e.home)
            || path.starts_with(&e.data)
            || path.components().any(|c| c.as_os_str() == ".git")
        {
            return Err(Code::ErrUnsafePath.into());
        }
        for s in [&rule, &skills, &mcp] {
            if s.is_empty()
                || s.starts_with('.')
                || s.ends_with('.')
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_- .".contains(c))
            {
                return Err(Code::ErrUnsafePath.into());
            }
        }
        if !rule.ends_with(".md")
            || !(mcp.ends_with(".json") || mcp.ends_with(".toml"))
            || skills.eq_ignore_ascii_case(&mcp)
            || skills.eq_ignore_ascii_case(&rule)
        {
            return Err(Code::ErrUnsafePath.into());
        }
        Some(Host {
            rule: path.join(rule),
            skills: path.join(skills),
            mcp: Some(path.join(mcp)),
        })
    } else {
        None
    };
    e.update_config(|c| {
        if let Some(h) = host {
            if c.custom_hosts.contains_key(&id) {
                return Err(Code::ErrConflict.into());
            }
            c.custom_hosts.insert(id, h);
        } else {
            c.custom_hosts.remove(&id);
        }
        Ok(())
    })?;
    val(e.hosts()?)
});
ipc!(global_status, false, |e, app, id: String, copy: bool| {
    e.global_status(&id, copy)
});
ipc!(global_sync, true, |e,
                         app,
                         id: String,
                         copy: bool,
                         replace: bool| {
    e.global_sync(&id, copy, replace)
});
ipc!(global_backups, false, |e, app, id: String| {
    val(e.global_backups(&id)?)
});
ipc!(global_rollback, true, |e, app, id: String, file: String| {
    if !e.global_backups(&id)?.contains(&file) {
        return Err(Code::ErrBackupMissing.into());
    }
    e.global_rollback(&id, Some(&file))
});
ipc!(skills, false, |e, app| {
    let src = e.config()?.source(None)?.root(&e)?;
    let mut sizes = BTreeMap::new();
    for s in SKILLS {
        sizes.insert(s, access::size(&src.join("skills").join(s)).ok());
    }
    val(sizes)
});
ipc!(validate_mcp, false, |e, app, id: String| {
    mcp::manage(&e, &id, None, false)
});
ipc!(write_mcp, true, |e,
                       app,
                       id: String,
                       name: String,
                       enabled: bool,
                       revision: String,
                       replace: bool| {
    mcp::manage(&e, &id, Some((&name, enabled, &revision)), replace)
});
project_ipc!(uat_init, true, |e, path, journey: Option<String>| {
    e.uat_init(&path, journey.as_deref())
});
project_ipc!(
    uat_request,
    true,
    |e, path, key: String, req: uat::Request| {
        e.uat_request(&path, &key, req)?;
        Ok(Value::Null)
    }
);
project_ipc!(uat_status, false, |e, path| { access::vault(&e, &path) });
project_ipc!(uat_remove, true, |e, path, key: String| {
    e.uat_remove(&path, &key)?;
    Ok(Value::Null)
});
project_ipc!(uat_authorizations, false, |e, path| {
    val(e.uat_authorizations(&path, None)?)
});
#[tauri::command]
pub async fn uat_edit(
    app: AppHandle,
    path: PathBuf,
    key: String,
    field: uat::Request,
    existing: bool,
    value: String,
) -> Result<Value> {
    let protected = Zeroizing::new(value);
    task(move || {
        audit::call("uat_edit", true, || {
            let e = crate::engine(&app)?;
            project_path(&e, &path)?;
            access::check_request(&path, &key, existing.then_some(&field))?;
            let origin = field.origin.clone();
            e.uat_edit(&path, &key, Some(field), protected, origin.as_deref())?;
            Ok(Value::Null)
        })
    })
    .await
}
project_ipc!(
    uat_key_update,
    true,
    |e, path, key: String, expected: uat::Request, change: uat::KeyUpdate| {
        access::check_request(&path, &key, Some(&expected))?;
        e.uat_key_update(&path, &key, change)?;
        Ok(Value::Null)
    }
);
ipc!(
    uat_authorize,
    true,
    |e, app, path: PathBuf, journey: String, cdp: String, start: String| {
        project_path(&e, &path)?;
        e.uat_authorize(&path, &journey, &cdp, &start)?;
        let _ = app.emit("desk-changed", ());
        Ok(Value::Null)
    }
);
ipc!(
    uat_authorization_approve,
    true,
    |e, app, path: PathBuf, expected: uat::Authorization| {
        project_path(&e, &path)?;
        if expected.state != uat::AuthorizationState::Pending {
            return Err(Code::ErrConflict.into());
        }
        let approved = e.uat_authorization_approve(&path, &expected, None)?;
        let _ = app.emit("desk-changed", ());
        val(approved)
    }
);
fn close_authorization(
    e: &Engine,
    path: &Path,
    id: &str,
    state: uat::AuthorizationState,
) -> Result<Value> {
    project_path(e, path)?;
    let matches = e
        .uat_authorizations(path, None)?
        .iter()
        .any(|item| item.id == id && item.state == state);
    if !matches || e.uat_authorization_revoke(path, Some(id), None)? != 1 {
        return Err(Code::ErrConflict.into());
    }
    Ok(json!(1))
}
ipc!(
    uat_authorization_reject,
    true,
    |e, app, path: PathBuf, id: String| {
        let result = close_authorization(&e, &path, &id, uat::AuthorizationState::Pending)?;
        let _ = app.emit("desk-changed", ());
        Ok(result)
    }
);
ipc!(
    uat_authorization_revoke,
    true,
    |e, app, path: PathBuf, id: String| {
        let result = close_authorization(&e, &path, &id, uat::AuthorizationState::Approved)?;
        let _ = app.emit("desk-changed", ());
        Ok(result)
    }
);
project_ipc!(
    uat_archive,
    true,
    |e, path, journey: String, keyword: String, expected: String| {
        access::archive(&e, &path, &journey, &keyword, &expected)
    }
);
project_ipc!(reports, false, |e, path| { access::reports(&e, &path) });
project_ipc!(uat_thumbnail, false, |e, path, file: String| {
    access::thumbnail(&e, &path, &file)
});
ipc!(
    open_uat_file,
    true,
    |e, app, path: PathBuf, file: String| {
        project_path(&e, &path)?;
        access::open_uat_file(&e, &app, &path, &file)
    }
);
project_ipc!(reveal_uat_path, false, |e, path, file: String| {
    let target = access::uat_path(&path, &file, true)?;
    if target.is_dir() {
        native::open_directory(&target)?;
    } else if target.is_file() {
        native::reveal(&target)?;
    } else {
        return Err(Code::ErrUnsafePath.into());
    }
    Ok(Value::Null)
});
ipc!(doctor, false, |e, app, path: Option<PathBuf>| {
    if let Some(p) = &path {
        project_path(&e, p)?
    }
    let mut v = match e.doctor(path.as_deref().unwrap_or(&e.home)) {
        Ok(v) => v,
        Err(err) if err.params["caches"].is_array() => {
            let mut v = err.params;
            v["error"] = json!(err.code);
            v
        }
        Err(err) => return Err(err),
    };
    if let Some(caches) = v["caches"].as_array_mut() {
        for c in caches {
            if c["exists"] == true
                && c["system_disk"] == true
                && let Some(s) = c["path"].as_str()
            {
                c["bytes"] = json!(access::size(Path::new(s)).ok());
            }
        }
    }
    Ok(v)
});
ipc!(
    flywheel_preview,
    false,
    |e, app, checkout: Option<PathBuf>| {
        if let Some(p) = &checkout {
            app.state::<Granted>().check("checkout", p)?
        }
        e.flywheel(Options {
            checkout,
            ..Default::default()
        })
    }
);
ipc!(flywheel, true, |e,
                      app,
                      checkout: Option<PathBuf>,
                      apply: Option<String>,
                      selected: Vec<String>,
                      export: bool| {
    if export == apply.is_some() || selected.is_empty() {
        return Err(Code::ErrArguments.into());
    }
    if apply.is_some() && !source_writable(e.config()?.source(None)?) {
        return Err(Code::ErrReadOnly.into());
    }
    if let Some(p) = &checkout {
        app.state::<Granted>().check("checkout", p)?
    }
    let target = if export {
        let Some(f) = app
            .dialog()
            .file()
            .add_filter("Patch", &["patch"])
            .set_file_name("hmh-lessons.patch")
            .blocking_save_file()
        else {
            return Ok(Value::Null);
        };
        let p = f.into_path().map_err(|_| Code::ErrUnsafePath)?;
        access::safe(&p)?;
        if p.extension().is_none_or(|x| x != "patch") {
            return Err(Code::ErrUnsafePath.into());
        }
        Some(p)
    } else {
        None
    };
    e.flywheel(Options {
        checkout,
        apply,
        export: target,
        selected: Some(selected),
    })
});
#[tauri::command]
pub async fn check_cli_update(app: AppHandle) -> std::result::Result<Value, cli::Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        audit::call("check_cli_update", false, || {
            cli::run(&crate::engine(&app)?, None)
        })
    })
    .await
    .map_err(|_| Code::ErrIo)?
}
#[tauri::command]
pub async fn update_cli_binary(
    app: AppHandle,
    expected: String,
) -> std::result::Result<Value, cli::Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        audit::call("update_cli_binary", true, || {
            cli::run(&crate::engine(&app)?, Some(&expected))
        })
    })
    .await
    .map_err(|_| Code::ErrIo)?
}
#[tauri::command]
pub fn window_action(app: AppHandle, action: String) -> Result<()> {
    native::action(&app, &action)
}
#[tauri::command]
pub fn update_hint(app: AppHandle, version: Option<String>) -> Result<()> {
    native::hint(&app, version)
}
#[tauri::command]
pub fn navigate(app: AppHandle, page: String) -> Result<()> {
    if !matches!(
        page.as_str(),
        "projects" | "vault" | "hosts" | "doctor" | "about" | "settings" | "main"
    ) {
        return Err(Code::ErrArguments.into());
    }
    native::show_main(&app);
    if page == "main" {
        return Ok(());
    }
    app.emit_to("main", "navigate", page)
        .map_err(|_| Code::ErrIo.into())
}
#[tauri::command]
pub fn tray_resize(app: AppHandle, height: f64) -> Result<()> {
    native::resize_tray(&app, height)
}
#[derive(Serialize)]
struct PendingApproval {
    path: PathBuf,
    #[serde(rename = "authorization")]
    request: uat::Authorization,
}
ipc!(tray_summary, false, |e, app| {
    let c = e.config()?;
    let mut pending = 0;
    let mut authorizations = vec![];
    for p in access::visible_projects(&e)? {
        if p.mode == project::Mode::Guest || access::safe(&p.path).is_err() {
            continue;
        }
        if let Ok(v) = access::key_status(&e, &p.path)
            && let Some(list) = v["keys"].as_array()
        {
            pending += list.iter().filter(|s| s["status"] != "ready").count()
        }
        if let Ok(items) = e.uat_authorizations(&p.path, None) {
            authorizations.extend(
                items
                    .into_iter()
                    .filter(|item| item.state == uat::AuthorizationState::Pending)
                    .map(|request| PendingApproval {
                        path: p.path.clone(),
                        request,
                    }),
            );
        }
    }
    let mut hosts = BTreeMap::new();
    for id in ["codex", "claude", "antigravity"] {
        let copy = c
            .extensions
            .get("hmh_desk")
            .is_some_and(|d| d["copy"][id] == true);
        let ok = e.global_status(id, copy).ok().and_then(|v| {
            v["items"]
                .as_object()
                .map(|m| m.values().all(|s| s == "CURRENT"))
        });
        hosts.insert(id, ok);
    }
    Ok(
        json!({"pending":pending,"authorizations":authorizations,"hosts":hosts,"theme":c.theme,"language":c.language,"follow_language":desk(&e)?["follow_language"],"update":native::version()}),
    )
});
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_and_cache_sources_never_allow_direct_application() {
        let temp = tempfile::tempdir().unwrap();
        let mut source = Source::new(
            "sample".into(),
            temp.path().to_string_lossy().into_owned(),
            None,
            None,
        )
        .unwrap();
        assert!(source_writable(&source));
        source.visibility = hmh_core::source::Visibility::Public;
        assert!(!source_writable(&source));
        source.visibility = hmh_core::source::Visibility::Private;
        source.url = temp
            .path()
            .join(".Hello-My-Harness/sources/sample")
            .to_string_lossy()
            .into_owned();
        assert!(!source_writable(&source));
    }
    #[test]
    fn reject_only_pending_requests_and_refresh_summary() {
        use uat::AuthorizationState::{Approved, Pending, Revoked};
        let (_temp, e, p, _) = crate::project_store::tests::fixture();
        std::fs::write(p.join(".gitignore"), "/uat-report/\n").unwrap();
        e.uat_init(&p, Some("checkout")).unwrap();
        let endpoint = format!("http://127.0.0.1:{}", 48971);
        let request = e
            .uat_authorization_request(&p, "checkout", "https://example.test", &endpoint)
            .unwrap();
        let vault = access::vault(&e, &p).unwrap();
        let summary = access::uat_summary(&e, &p, &vault);
        assert_eq!(summary["pending_authorizations"], 1);
        assert_eq!(summary["active_journeys"], 1);
        let tray = val(PendingApproval {
            path: p.clone(),
            request: request.clone(),
        })
        .unwrap();
        assert_eq!(tray["path"], json!(p));
        assert_eq!(tray["authorization"], json!(request));
        assert!(close_authorization(&e, &p, &request.id, Approved).is_err());
        close_authorization(&e, &p, &request.id, Pending).unwrap();
        assert!(close_authorization(&e, &p, &request.id, Pending).is_err());
        assert_eq!(e.uat_authorizations(&p, None).unwrap()[0].state, Revoked);
        assert_eq!(
            access::uat_summary(&e, &p, &vault)["pending_authorizations"],
            0
        );
    }
    #[test]
    fn shared_config_preserves_unknown_fields() {
        let t = tempfile::tempdir().unwrap();
        let e = Engine::new(t.path().into());
        e.update_config(|c| {
            c.extensions.insert("other".into(), json!(42));
            Ok(())
        })
        .unwrap();
        save(
            &e,
            &Prefs {
                list: Some(true),
                theme: Some(Theme::Dark),
                ..Default::default()
            },
        )
        .unwrap();
        let c = e.config().unwrap();
        assert_eq!(c.theme, Theme::Dark);
        assert_eq!(c.extensions["other"], 42);
        assert_eq!(c.extensions["hmh_desk"]["list"], true);
        assert!(serde_json::from_value::<Prefs>(json!({"sources":[]})).is_err());
    }
    #[test]
    fn workflow_is_scoped_to_known_projects_and_leaves_cli_registry_unchanged() {
        let (_temp, e, path, _) = crate::project_store::tests::fixture();
        let registry = e.data.join("projects.json");
        let before = std::fs::read(&registry).unwrap();
        let guest = e.home.join("docs-site");
        e.update_config(|c| {
            c.extensions.insert("other".into(), json!(42));
            c.extensions.insert(
                "hmh_desk".into(),
                json!({"guests":[guest],"list":true,"future":7}),
            );
            Ok(())
        })
        .unwrap();
        for project in [&path, &guest] {
            let patch = serde_json::from_value(json!({
                "board_view":"workflow","workflow":{"path":project,"state":"review"}
            }))
            .unwrap();
            save(&e, &patch).unwrap();
        }
        let config = e.config().unwrap();
        let prefs = &config.extensions["hmh_desk"];
        assert_eq!(prefs["board_view"], "workflow");
        assert_eq!(prefs["workflow"][path.to_string_lossy().as_ref()], "review");
        assert_eq!(
            prefs["workflow"][guest.to_string_lossy().as_ref()],
            "review"
        );
        assert_eq!(prefs["list"], true);
        assert_eq!(prefs["future"], 7);
        assert_eq!(config.extensions["other"], 42);
        assert_eq!(std::fs::read(registry).unwrap(), before);
        assert!(!path.join("AGENTS.md").exists());
        let unknown = serde_json::from_value(json!({
            "workflow":{"path":e.home.join("unknown"),"state":"complete"}
        }))
        .unwrap();
        assert_eq!(
            save(&e, &unknown).unwrap_err().code,
            Code::ErrProjectMissing
        );
        assert!(
            serde_json::from_value::<Prefs>(json!({
                "workflow":{"path":path,"state":"Production"}
            }))
            .is_err()
        );
    }
    #[test]
    fn ipc_code_params() {
        let e = Code::ErrConflict.with(json!({"items":["rule"]}));
        assert_eq!(
            val(e).unwrap(),
            json!({"code":"ERR_CONFLICT","params":{"items":["rule"]}})
        )
    }
}
