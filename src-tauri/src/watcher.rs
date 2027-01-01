use crate::{access, locale, native};
use hmh_core::{Engine, project::Mode, uat};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
const DELAY: Duration = Duration::from_millis(200);
#[derive(Default)]
struct Debounce(Option<Instant>);
impl Debounce {
    fn hit(&mut self, now: Instant) {
        self.0 = Some(now + DELAY)
    }
    fn take(&mut self, now: Instant) -> bool {
        if self.0.is_some_and(|t| now >= t) {
            self.0 = None;
            true
        } else {
            false
        }
    }
}
fn parents(e: &Engine) -> HashSet<PathBuf> {
    let mut dirs = HashSet::new();
    dirs.insert(if e.data.exists() {
        e.data.clone()
    } else {
        e.home.clone()
    });
    let vault = e.data.join("vault");
    if vault.is_dir() && access::safe(&vault).is_ok() {
        dirs.insert(vault.clone());
    }
    if let Ok(projects) = access::visible_projects(e) {
        for project in projects {
            if project.mode == Mode::Guest || access::safe(&project.path).is_err() {
                continue;
            }
            if let Ok(id) = uat::repo_id(&project.path) {
                let dir = vault.join(id);
                if dir.is_dir() && access::safe(&dir).is_ok() {
                    dirs.insert(dir);
                }
            }
            let report = project.path.join("uat-report");
            dirs.insert(project.path);
            for dir in [report.join("active"), report.join("archive"), report] {
                if dir.is_dir() && access::safe(&dir).is_ok() {
                    dirs.insert(dir);
                }
            }
        }
    }
    dirs
}
fn pending(e: &Engine) -> BTreeSet<(PathBuf, String)> {
    let mut items = BTreeSet::new();
    if let Ok(projects) = access::visible_projects(e) {
        for project in projects {
            if project.mode == Mode::Guest || access::safe(&project.path).is_err() {
                continue;
            }
            if let Ok(requests) = e.uat_authorizations(&project.path, None) {
                for request in requests
                    .into_iter()
                    .filter(|r| r.state == uat::AuthorizationState::Pending)
                {
                    items.insert((project.path.clone(), format!("auth/{}", request.id)));
                }
            }
            if let Ok(v) = access::key_status(e, &project.path)
                && let Some(fields) = v["keys"].as_array()
            {
                for field in fields {
                    if field["status"] != "ready"
                        && let Some(key) = field["key"].as_str()
                    {
                        items.insert((
                            project.path.clone(),
                            format!("key/{key}/{}", field["status"]),
                        ));
                    }
                }
            }
        }
    }
    items
}
fn relevant(ev: &notify::Event) -> bool {
    !matches!(ev.kind, EventKind::Access(_))
        && ev.paths.iter().any(|p| {
            p.parent()
                .and_then(|parent| parent.file_name())
                .is_some_and(|name| matches!(name.to_str(), Some("vault" | "active" | "archive")))
                || matches!(
                    p.file_name().and_then(|s| s.to_str()),
                    Some(
                        "projects.json"
                            | "uat-report"
                            | "uat-secrets.schema.json"
                            | "authorizations.json"
                            | "vault"
                            | "secrets.enc.json"
                            | "active"
                            | "archive"
                            | ".hello-my-harness"
                            | "config.json"
                    )
                )
        })
}
pub fn start(app: AppHandle, e: Engine) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::sync_channel(32);
        let Ok(mut watcher) =
            notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
                if ev.is_ok_and(|v| relevant(&v)) {
                    let _ = tx.try_send(());
                }
            })
        else {
            crate::audit::system("watcher", 0, "ERR_IO");
            return;
        };
        let mut dirs = HashSet::new();
        let mut before = None::<BTreeSet<_>>;
        let mut debounce = Debounce::default();
        let mut refresh = true;
        loop {
            if refresh {
                let next = parents(&e);
                for path in dirs.difference(&next) {
                    let _ = watcher.unwatch(path);
                }
                for path in next.difference(&dirs) {
                    let _ = watcher.watch(path, RecursiveMode::NonRecursive);
                }
                dirs = next;
                let now = pending(&e);
                native::badge(&app, !now.is_empty());
                if let Some(prev) = before.as_ref() {
                    if now.difference(prev).next().is_some() {
                        let _ = app
                            .notification()
                            .builder()
                            .title("HMH Desk")
                            .body(locale(
                                crate::language(&e, &e.config().unwrap_or_default()),
                                "notify",
                            ))
                            .show();
                    }
                    let _ = app.emit("desk-changed", ());
                }
                before = Some(now);
                refresh = false;
            }
            let wait = debounce.0.map_or(Duration::from_secs(60), |t| {
                t.saturating_duration_since(Instant::now())
            });
            match rx.recv_timeout(wait) {
                Ok(()) => debounce.hit(Instant::now()),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    refresh = debounce.take(Instant::now()) || parents(&e) != dirs;
                }
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesce_trailing_edge() {
        let mut d = Debounce::default();
        let t = Instant::now();
        d.hit(t);
        d.hit(t + Duration::from_millis(140));
        assert!(!d.take(t + Duration::from_millis(339)));
        assert!(d.take(t + Duration::from_millis(340)));
        assert!(!d.take(t + Duration::from_secs(1)))
    }
    #[test]
    fn filter_atomic_replacements() {
        let ev = notify::Event::new(EventKind::Any).add_path("x/tmp".into());
        assert!(!relevant(&ev));
        assert!(relevant(&ev.add_path("x/projects.json".into())))
    }
    #[test]
    fn observes_new_vault_and_approval_events() {
        for path in [
            "x/vault",
            "x/vault/repo",
            "x/vault/repo/authorizations.json",
            "x/active/demo",
        ] {
            assert!(relevant(
                &notify::Event::new(EventKind::Create(notify::event::CreateKind::Any))
                    .add_path(path.into())
            ));
        }
    }
}
