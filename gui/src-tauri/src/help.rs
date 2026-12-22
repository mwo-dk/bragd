//! F1 → Features, the notice area (notices once, hints a few times, the update notice), and what
//! Settings opens outside Bragd: config.toml in the system's editor, a translation issue and
//! the docs in the browser.

use bragd_core::config::Config;
use bragd_core::notices::{self, Notice};
use bragd_core::state::AppState;
use bragd_core::{features, history, i18n, t, update};
use tauri_plugin_opener::OpenerExt;

use crate::Ctx;

/// F1 → Features of the Families that are on, filtered by `query` (case and accents aside).
#[tauri::command]
pub fn feature_list(query: String, ctx: tauri::State<'_, Ctx>) -> Vec<features::Entry> {
    features::list(&ctx.cfg(), &query)
}

/// Learn the app: the walkthroughs of the features that show, with what was reached of each.
#[tauri::command]
pub fn walk_list(ctx: tauri::State<'_, Ctx>) -> Vec<bragd_core::walk::View> {
    bragd_core::walk::list(&ctx.cfg(), &AppState::load())
}

/// The walkthrough `id` started over (`n` 0), or its step `n` (from 1) was done; counted in
/// state.json only.
#[tauri::command]
pub fn walk_reach(id: String, n: usize) {
    let _ = AppState::update(|st| bragd_core::walk::reach(st, &id, n));
}

/// The hints shown at start, a few times each (`notices::hint_due`).
const HINTS: [&str; 3] = ["sidebar", "features", "wizard"];

/// Every notice still to show; with `start`, the first hint due, counted as shown once more.
#[tauri::command]
pub fn notice_list(start: bool, ctx: tauri::State<'_, Ctx>) -> Vec<Notice> {
    list(&ctx.cfg(), start)
}

fn list(cfg: &Config, start: bool) -> Vec<Notice> {
    let all = |st: &AppState| {
        let mut out = notices::all(cfg, st);
        out.extend(notices::calls_off(crate::friends::shown(cfg), crate::friends::calls(), st));
        out
    };
    if !start {
        return all(&AppState::load());
    }
    AppState::update(|st| {
        let mut out = all(st);
        out.extend(hint(cfg, st, None));
        out
    })
    .0
}

/// The hints that apply to the user of `cfg`: the sidebar's Families hint only when it lists
/// Families (one Family's items are listed at once).
fn hints(cfg: &Config) -> Vec<&'static str> {
    let families = matches!(bragd_core::settings::sidebar(cfg), bragd_core::settings::Sidebar::Families { .. });
    HINTS.into_iter().filter(|h| families || *h != "sidebar").collect()
}

/// The next hint due (after `after`), counted as shown once more; the caller saves `st`.
fn hint(cfg: &Config, st: &mut AppState, after: Option<&str>) -> Option<Notice> {
    let h = notices::next_hint(st, &hints(cfg), after)?;
    Some(Notice { id: format!("hint:{h}"), text: t!(&format!("hint.{h}")), settings: None, copy: None, turn_on: None })
}

/// Entering a Family's place: chess offers the Lichess tablebase lookups while they are off, at
/// most once a run and a few runs in all (`notices::tablebase_hint`).
#[tauri::command]
pub fn family_hint(family: String, ctx: tauri::State<'_, Ctx>) -> Option<Notice> {
    static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if family != "chess" || ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    AppState::update(|st| notices::tablebase_hint(&ctx.cfg(), st)).0
}

/// A notice was closed: a notice is not shown again; a hint only this time, and the next hint
/// due comes in its place.
#[tauri::command]
pub fn notice_dismiss(id: String, ctx: tauri::State<'_, Ctx>) -> Option<Notice> {
    let cfg = ctx.cfg();
    if let Some(h) = id.strip_prefix("hint:") {
        // A hint of the start list brings the next of it; one of another kind (a key named) none.
        return hints(&cfg).contains(&h).then(|| AppState::update(|st| hint(&cfg, st, Some(h))).0).flatten();
    }
    let _ = AppState::update(|st| notices::dismiss(st, &id));
    None
}

/// Asks for a newer version when due and the check is on (never with BRAGD_OFFLINE), then
/// every notice again. Starts the day's engine image housekeeping beside it. Up to a few seconds: run off the main thread.
#[tauri::command]
pub async fn update_check(ctx: tauri::State<'_, Ctx>) -> Result<Vec<Notice>, String> {
    let cfg = ctx.cfg();
    let housekept = cfg.clone();
    std::thread::spawn(move || crate::engines::housekeeping(&housekept));
    tauri::async_runtime::spawn_blocking(move || {
        if cfg.updates.check {
            bragd_core::tips::used("update");
        }
        update::check(&cfg);
        list(&cfg, false)
    })
    .await
    .map_err(|e| e.to_string())
}

/// config.toml in the system's editor, made first with its format alone when it is not there yet.
#[tauri::command]
pub fn open_config(app: tauri::AppHandle) -> Result<(), String> {
    let path = Config::path().ok_or_else(|| t!("config.no_folder"))?;
    if !path.exists() {
        bragd_core::fs::replace(&path, format!("format = {}\n", bragd_core::config::FORMAT.version()).as_bytes(), true).map_err(|e| e.to_string())?;
    }
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|e| t!("settings.open_failed", "what" => "config.toml", "error" => e))
}

/// A new GitHub issue for a better translation of the current language, in the browser,
/// naming the text the user typed (`shown`) and its key.
#[tauri::command]
pub fn suggest_translation(shown: String, app: tauri::AppHandle) -> Result<(), String> {
    open(&app, &i18n::suggest_url(i18n::language(), &shown))
}

/// A web page in the browser: only http(s) addresses (the docs, an engine's site, a server).
#[tauri::command]
pub fn open_url(url: String, app: tauri::AppHandle) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("{url}: not a web address"));
    }
    open(&app, &url)
}

pub fn open(app: &tauri::AppHandle, url: &str) -> Result<(), String> {
    app.opener().open_url(url, None::<&str>).map_err(|e| t!("settings.open_failed", "what" => url, "error" => e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Someone who plays one game has no Families in the sidebar to click: no hint says to.
    #[test]
    fn the_sidebar_hint_is_for_a_sidebar_of_families() {
        assert!(hints(&Config::default()).contains(&"sidebar"));
        let only_go = Config::parse("[families.family]\nchess = false\nxiangqi = false\nshogi = false\ndraughts = false\ntafl = false\nbackgammon = false\nur = false\nsenet = false\n").unwrap();
        assert_eq!(hints(&only_go), ["features", "wizard"]);
    }
}

/// A key on Play or a board was used: the keyboard's usage signal (`tips`).
#[tauri::command]
pub fn key_used() {
    bragd_core::tips::used("keys");
}

/// An action of Play ran, by its key or (`!by_key`) from its button: the hint that names its key
/// once only the button ever ran it (`notices::ran_in`); counted.
#[tauri::command]
pub fn action_ran(action: String, by_key: bool, can_show: bool) -> Option<Notice> {
    AppState::update(|st| notices::ran_in(&action, by_key, can_show, st).0).0
}

/// Back: one way back per window, kept while the window is open (`bragd_core::history`).
#[derive(Default)]
pub struct Ways(std::sync::Mutex<std::collections::HashMap<String, history::History>>);

/// The window goes from `from` to `to`; whether Back now has somewhere to go.
#[tauri::command]
pub fn nav_go(from: history::Place, to: history::Place, window: tauri::Window, ways: tauri::State<'_, Ways>) -> bool {
    ways.0.lock().unwrap_or_else(|e| e.into_inner()).entry(window.label().to_owned()).or_default().go(from, &to)
}

/// Back: where the window was, and whether there is somewhere further back.
#[tauri::command]
pub fn nav_back(window: tauri::Window, ways: tauri::State<'_, Ways>) -> Option<(history::Place, bool)> {
    let mut all = ways.0.lock().unwrap_or_else(|e| e.into_inner());
    let way = all.get_mut(window.label())?;
    let place = way.back()?;
    bragd_core::tips::used("back");
    Some((place, way.can_back()))
}
