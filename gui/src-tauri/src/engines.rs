//! The Engines item of each Family: the engines Bragd knows for its Variants and those added
//! by their path, whether each is there to run, the default one per Variant, their options,
//! and an engine's move when it plays a Side in Play.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use bragd_core::config::Config;
use bragd_core::state::AppState;
use bragd_core::i18n;
use bragd_engines::known::{self, Known};
use bragd_engines::options::{self, EngineInfo, OptionStore};
use bragd_engines::seam;
use bragd_engines::session::{Engine, Program, Session, think};
use bragd_engines::{Limit, images, network};
use bragd_games::Family;
use serde::Serialize;
use serde_json::Value;

/// What the Engines items keep between calls: each engine's options as it last said them,
/// the engine playing a Side with a count of the moves asked of it (a newer ask stops the one
/// thinking), the pulls that failed, the pulls under way (each with the flag
/// that cuts its wait short), and the network downloads, by engine.
#[derive(Default)]
pub struct Held {
    info: Mutex<HashMap<String, EngineInfo>>,
    playing: Mutex<Option<(String, Engine)>>,
    asked: std::sync::atomic::AtomicU64,
    pulls: std::sync::Arc<Mutex<HashMap<String, String>>>,
    running: std::sync::Arc<Mutex<HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
    networks: std::sync::Arc<Mutex<HashMap<String, NetworkJob>>>,
}

/// A network download under way or done.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkJob {
    done: u64,
    total: u64,
    finished: bool,
    error: Option<String>,
}

/// The evaluation network an engine's image needs, as its card shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkView {
    /// Downloaded and checked.
    present: bool,
    /// What one download takes, and where from.
    size: String,
    from: String,
    /// The licence the user agrees to, as the release ships it.
    licence: String,
    job: Option<NetworkJob>,
}

pub use bragd_engines::local::*;

/// Once a day: moves the pins of Bragd's images on to this version's and removes those no
/// engine used for 90 days (`images::housekeeping`). Nothing when containers are off, without a
/// runtime, or with `BRAGD_OFFLINE`. Pulls a new pin only of an image that was already pulled,
/// so it can take a while: run it on a thread.
pub fn housekeeping(cfg: &Config) {
    // One round at a time in this process: the check that starts it may come again meanwhile.
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if BUSY.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    housekeep(cfg);
    BUSY.store(false, std::sync::atomic::Ordering::Release);
}

fn housekeep(cfg: &Config) {
    let now = bragd_core::fs::now();
    let st = AppState::load();
    let mut images = images::ImageState { used: st.images_used, checked: st.images_checked };
    if std::env::var_os("BRAGD_OFFLINE").is_some() || !images.due(now) {
        return;
    }
    let Some(rt) = runtime(cfg) else { return };
    let stop = std::sync::atomic::AtomicBool::new(false);
    // One try per round: a pin that could not move is tried again tomorrow.
    images::housekeeping(&rt.path, &mut images, &known::images(), now, |i| images::pull(&rt.path, i, &stop, &|_| false));
    let _ = AppState::update(|st| {
        st.images_used = images.used;
        st.images_checked = images.checked;
    });
}

/// An engine as the Engines page lists it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineRow {
    key: String,
    name: String,
    added: bool,
    state: Availability,
    /// What to do when it is not there to run.
    hint: String,
    /// Its download page; empty when it has none.
    site: String,
    /// Its pull under way: the runtime's last line.
    pulling: Option<String>,
    /// Its pull waiting to try again after a passing fault.
    waiting: Option<PullWait>,
    /// Why its pull failed for good.
    failed: Option<String>,
    variants: Vec<String>,
    /// The network its image needs, when it needs one and is not installed.
    network: Option<NetworkView>,
}

/// A pull waiting after a passing fault: why, when it tries again (Unix seconds), and the
/// runtime's own words.
#[derive(Serialize)]
pub struct PullWait {
    why: String,
    at: u64,
    detail: String,
}

/// Why a pull failed, in the user's language.
fn pull_why(e: &images::PullError) -> String {
    match e.fault {
        images::Fault::Network => i18n::tr("engines.pull.no_network", &[]),
        images::Fault::Registry => i18n::tr("engines.pull.busy", &[]),
        images::Fault::Lasting | images::Fault::Stopped => e.detail.clone(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantRow {
    key: &'static str,
    name: String,
    engines: Vec<String>,
    /// The engine chosen for it; empty: automatic.
    chosen: String,
    /// The one it gets now.
    current: Option<String>,
    /// Engines play it, but none is ready yet.
    waiting: bool,
}

#[derive(Serialize)]
pub struct Page {
    variants: Vec<VariantRow>,
    engines: Vec<EngineRow>,
}

pub fn page(cfg: &Config, held: &Held, family: Family) -> Page {
    let availability = availabilities(cfg);
    let variants: Vec<VariantRow> = family
        .variants()
        .filter(|v| cfg.variant_on(v.key))
        .map(|v| {
            let chosen = cfg.engines.default.get(v.key).cloned().unwrap_or_default();
            // Only engines there to run are offered, and the one chosen before, whatever it is now.
            let all = engines_for(cfg, v.key);
            let engines: Vec<String> = all.iter().filter(|k| **k == chosen || availability(k).ready()).cloned().collect();
            VariantRow { key: v.key, name: i18n::tr(&format!("variant.{}", v.key), &[]), waiting: engines.is_empty() && !all.is_empty(), engines, chosen, current: default_by(cfg, v.key, &availability) }
        })
        .collect();
    let mut keys: Vec<String> = vec![];
    for v in family.variants() {
        for k in engines_for(cfg, v.key) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let pulling = images::pulling();
    let waiting = images::waiting();
    let failed = crate::lock(&held.pulls).clone();
    let downloads = crate::lock(&held.networks).clone();
    let engines = keys
        .into_iter()
        .map(|key| {
            let k = known::known(&key);
            let state = availability(&key);
            let hint = match (&state, k) {
                // Running from a checkout with images allowed: the image can be built here.
                (Availability::NoImage, Some(k)) if k.dev_image(known::dev_images()).is_some() => i18n::tr("engines.build_here", &[("command", &format!("tools/dev/images.sh {}", k.key))]),
                (Availability::NoImage | Availability::NoRuntime | Availability::ContainersOff | Availability::NoImagesHere | Availability::Pull { .. }, Some(k)) => i18n::tr("engines.install_hint_package", &[("program", k.programs[0])]), // its download page is a button
                (Availability::Gone { .. }, _) => i18n::tr("engines.gone", &[("name", &key)]),
                _ => String::new(),
            };
            let image = k.and_then(Known::image);
            let variants = family.variants().filter(|v| engines_for(cfg, v.key).contains(&key)).map(|v| i18n::tr(&format!("variant.{}", v.key), &[])).collect();
            // Only an image needs the network: an installed engine brings its own, and an image
            // that cannot be had yet needs none.
            let network = network::for_engine(&key).filter(|_| matches!(state, Availability::Pull { .. } | Availability::Pulled { .. } | Availability::Built { .. })).map(|n| NetworkView {
                present: networks_folder().is_ok_and(|f| n.path(&f).is_file()),
                size: bragd_core::i18n::bytes(n.archive_size),
                from: n.archive.to_string(),
                licence: n.licence.to_string(),
                job: downloads.get(&key).cloned(),
            });
            EngineRow {
                network,
                name: k.map_or_else(|| key.clone(), |k| k.name.to_string()),
                site: k.map(|k| k.site.to_string()).unwrap_or_default(),
                added: k.is_none(),
                pulling: image.as_ref().and_then(|i| pulling.get(i).cloned()),
                waiting: image.as_ref().and_then(|i| waiting.get(i)).map(|w| PullWait { why: pull_why(&w.error), at: w.at, detail: w.error.detail.clone() }),
                failed: failed.get(&key).cloned(),
                key,
                state,
                hint,
                variants,
            }
        })
        .collect();
    Page { variants, engines }
}

/// Downloads the network the engine `key`'s image needs, on a thread; the page asks how far
/// it is. Pressed under the network's licence, which is the user's consent to it.
pub fn download_network(held: &Held, key: &str) -> Result<(), String> {
    if bragd_core::offline() {
        return Err(i18n::tr("tablebases.offline", &[]));
    }
    let n = network::for_engine(key).ok_or_else(|| i18n::tr("engines.unknown", &[("name", key)]))?;
    let jobs = held.networks.clone();
    {
        let mut all = crate::lock(&jobs);
        if all.get(key).is_some_and(|j| !j.finished) {
            return Err(i18n::tr("tablebases.busy", &[]));
        }
        all.insert(key.into(), NetworkJob { total: n.archive_size, ..Default::default() });
    }
    let key = key.to_string();
    let folder = networks_folder()?;
    std::thread::spawn(move || {
        let r = n.download(&folder, &bragd_engines::fetch::Http, &mut |done, total| {
            if let Some(j) = crate::lock(&jobs).get_mut(&key) {
                (j.done, j.total) = (done, total);
            }
            true
        });
        if let Some(j) = crate::lock(&jobs).get_mut(&key) {
            j.finished = true;
            j.error = r.err();
        }
    });
    Ok(())
}

/// Chooses the engine `engine` for `variant` (empty: automatic).
pub fn set_default(variant: &str, engine: &str) -> Result<Config, String> {
    if engine.is_empty() { Config::remove_value(&["engines", "default", variant]) } else { Config::save_value(&["engines", "default", variant], engine.into()) }
}

/// Adds the program at `path`, chosen in the file dialog, as an engine of `family`, once it has
/// answered in one of the Family's protocols. Only a file named in full is started: never a
/// name looked up on PATH. One that says it is an engine Bragd knows (Stockfish) becomes that
/// engine's program; any other is added under its own name.
pub fn add(family: Family, chosen: &std::path::Path) -> Result<Config, String> {
    let path = &chosen.display().to_string();
    let p = Some(chosen.to_path_buf()).filter(|p| p.is_absolute() && p.is_file()).ok_or_else(|| i18n::tr("engines.no_file", &[("path", path)]))?;
    let program = Program::Installed { path: p.clone(), args: vec![] };
    let e = Engine::start_any(&program, seam::protocols(family), Duration::from_secs(10), &|| false).map_err(|e| i18n::tr("engines.no_start", &[("name", path), ("why", &e.to_string())]))?;
    let name = options::engine_key(&e.about().name);
    drop(e);
    let key: String = name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    let key = if key.is_empty() { "engine".into() } else { key };
    let path = p.display().to_string();
    if known::known(&key).is_none() {
        Config::save_value(&["engines", "added", &key], family.key().into())?;
    }
    Config::save_value(&["engines", "paths", &key], path.as_str().into())
}

/// Takes an added engine out, or the path set for a known one.
pub fn remove(cfg: &Config, key: &str) -> Result<Config, String> {
    for (variant, _) in cfg.engines.default.iter().filter(|(_, e)| *e == key) {
        Config::remove_value(&["engines", "default", variant])?;
    }
    Config::remove_value(&["engines", "added", key])?;
    Config::remove_value(&["engines", "paths", key])
}

/// Starts the engine `key` for `variant` and lists its options with the values set.
pub fn options_of(cfg: &Config, held: &Held, key: &str, variant: &str) -> Result<EngineInfo, String> {
    let chosen = resolve(cfg, key, variant)?;
    let (e, _) = start(cfg, &chosen, variant, &|| false)?;
    let store = OptionStore::load(&store_path()?).unwrap_or_default();
    let info = EngineInfo::new(e.about(), chosen.program.container(), &store);
    crate::lock(&held.info).insert(key.to_string(), info.clone());
    Ok(info)
}

/// Sets (or with None clears) one option of the engine `key`, listed before by `options_of`.
pub fn set_option(held: &Held, key: &str, name: &str, value: Option<&Value>) -> Result<EngineInfo, String> {
    let mut all = crate::lock(&held.info);
    let info = all.get_mut(key).ok_or_else(|| i18n::tr("engines.unknown", &[("name", key)]))?;
    let store = options::set_option(&store_path()?, info, name, value)?;
    info.refresh(&store);
    Ok(info.clone())
}

pub fn reset_options(held: &Held, key: &str) -> Result<EngineInfo, String> {
    let mut all = crate::lock(&held.info);
    let info = all.get_mut(key).ok_or_else(|| i18n::tr("engines.unknown", &[("name", key)]))?;
    let store = options::reset_options(&store_path()?, &info.key)?;
    info.refresh(&store);
    Ok(info.clone())
}

/// Pulls the image of the engine `key` on a thread of its own; its progress shows on the page.
/// After a passing fault the pull waits and tries again by itself; asked again while it waits
/// (Retry now), it tries at once rather than starting a second pull.
pub fn pull(cfg: &Config, held: &Held, key: &str) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let k = known::known(key).ok_or_else(|| i18n::tr("engines.unknown", &[("name", key)]))?;
    let image = k.image().ok_or_else(|| i18n::tr("engines.state.no_image", &[]))?;
    let rt = runtime(cfg).ok_or_else(|| i18n::tr("engines.state.no_runtime", &[]))?;
    let wake = {
        let mut running = crate::lock(&held.running);
        if let Some(w) = running.get(key) {
            w.store(true, Ordering::Relaxed);
            return Ok(());
        }
        let w = std::sync::Arc::new(AtomicBool::new(false));
        running.insert(key.to_string(), w.clone());
        w
    };
    let (key, name, pulls, running) = (key.to_string(), k.name.to_string(), held.pulls.clone(), held.running.clone());
    crate::lock(&pulls).remove(&key);
    std::thread::spawn(move || {
        let stop = AtomicBool::new(false);
        let r = images::pull(&rt.path, &image, &stop, &|d| {
            images::rest(&image, d, &|| wake.swap(false, Ordering::Relaxed));
            true
        });
        crate::lock(&running).remove(&key);
        if let Err(e) = r {
            crate::lock(&pulls).insert(key, i18n::tr("engines.pull.failed", &[("name", &name), ("why", &pull_why(&e))]));
        }
    });
    Ok(())
}

/// An engine's move in Play.
#[derive(Serialize)]
pub struct Moved {
    pub entry: String,
    pub notation: String,
}

/// The move of the engine `key` (or the Variant's default) in the Game `entries`, thinking
/// `ms` milliseconds, at `skill` (0 to 20, where the engine has a skill level). The engine
/// stays running for the next move.
#[allow(clippy::too_many_arguments, reason = "the Game, the engine and how it plays, as the command takes them")]
pub fn engine_move(cfg: &Config, held: &Held, variant: &str, initial: Option<&str>, entries: &[String], key: Option<&str>, ms: u32, skill: Option<u8>) -> Result<Moved, String> {
    use std::sync::atomic::Ordering;
    let key = key.filter(|k| !k.is_empty()).map(String::from).or_else(|| default_for(cfg, variant)).ok_or_else(|| i18n::tr("engines.none_for", &[]))?;
    // Asking stops the move asked before, so this one waits only for that engine to stop.
    let me = held.asked.fetch_add(1, Ordering::SeqCst) + 1;
    let stopped = || held.asked.load(Ordering::SeqCst) != me;
    let mut playing = crate::lock(&held.playing);
    let id = format!("{key} {variant}");
    if playing.as_ref().is_none_or(|(k, _)| *k != id) {
        *playing = None;
        let chosen = resolve(cfg, &key, variant)?;
        let (e, _) = start(cfg, &chosen, variant, &stopped).map_err(|e| if stopped() { i18n::tr("engines.stopped", &[]) } else { e })?;
        *playing = Some((id, e));
    }
    let (_, e) = playing.as_mut().expect("started above");
    let notation = seam::notation(variant, e.protocol(), &e.about().name);
    if let (Some(s), Some(o)) = (skill, e.about().option("Skill Level").cloned()) {
        let _ = e.set_option(&o.name, &s.to_string());
    }
    let (asked, state) = seam::position(variant, initial, entries, notation)?;
    let a = match think(e, &asked, Limit::Time(ms.clamp(50, 60_000)), 1, &stopped, &mut |_| {}) {
        Ok(a) => a,
        Err(err) => {
            *playing = None;
            return Err(if stopped() { i18n::tr("engines.stopped", &[]) } else { err.to_string() });
        }
    };
    let best = a.best.ok_or_else(|| i18n::tr("engines.no_move", &[]))?;
    let m = seam::entry(&state, notation, &best).ok_or_else(|| i18n::tr("engines.illegal", &[("move", &best)]))?;
    Ok(Moved { entry: m.wire.clone(), notation: m.notation.clone() })
}

/// Stops the engine's move under way in Play, if any: Play was left.
pub fn stop_move(held: &Held) {
    held.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Runs `f` with a fake container runtime that has no image, and no engine installed whatever
/// this machine has, and fails when `f` asks the runtime about none, or about an image more than once.
#[cfg(all(test, unix))]
pub(crate) fn asks_once_per_image(name: &str, f: impl FnOnce(&Config)) {
    let d = std::env::temp_dir().join(format!("bragd-gui-asks-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let rt = bragd_engines::fake_program(&d, "podman", &format!("echo \"$*\" >> {}/log\nexit 1", d.display()));
    let mut cfg = Config::default();
    cfg.engines.containers = true;
    cfg.engines.runtime = rt.display().to_string();
    bragd_engines::tools::only_in(&d.join("none"), || f(&cfg));
    let log = std::fs::read_to_string(d.join("log")).unwrap_or_default();
    std::fs::remove_dir_all(&d).unwrap();
    let mut lines: Vec<&str> = log.lines().collect();
    let all = lines.len();
    lines.sort();
    lines.dedup();
    assert!(all > 0, "the runtime was not asked");
    assert_eq!(all, lines.len(), "an image asked about more than once:\n{log}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 717: the page shows one engine in many rows, and asks the runtime about each image
    /// once per call, not once per row.
    #[cfg(unix)]
    #[test]
    fn the_page_asks_the_runtime_once_per_image() {
        asks_once_per_image("page", |cfg| drop(page(cfg, &Held::default(), Family::Chess)));
    }

    #[test]
    fn engines_for_a_variant_and_where_they_stand() {
        let mut cfg = Config::default();
        assert_eq!(engines_for(&cfg, "xiangqi"), ["fairy-stockfish", "pikafish", "elephanteye"]);
        assert!(engines_for(&cfg, "checkers").is_empty());
        cfg.engines.added.insert("my-engine".into(), "chess".into());
        cfg.engines.paths.insert("my-engine".into(), "/nonexistent/my-engine".into());
        assert_eq!(engines_for(&cfg, "seirawan").last().map(String::as_str), Some("my-engine"));
        assert!(!engines_for(&cfg, "shogi").contains(&"my-engine".to_string()));
        assert!(matches!(availability(&cfg, "my-engine"), Availability::Gone { .. }));
        // An engine Bragd has no image of is never offered one, and no runtime is asked about it.
        cfg.engines.paths.insert("yaneuraou".into(), "/nonexistent/yaneuraou".into());
        cfg.engines.containers = true;
        if known::known("yaneuraou").unwrap().installed().is_none() {
            assert_eq!(availability(&cfg, "yaneuraou"), Availability::NoImage);
            assert!(resolve(&cfg, "yaneuraou", "shogi").is_err());
        }
        cfg.engines.default.insert("xiangqi".into(), "pikafish".into());
        assert_eq!(default_for(&cfg, "xiangqi").as_deref(), Some("pikafish"));
        cfg.engines.default.insert("xiangqi".into(), "stockfish".into());
        assert_ne!(default_for(&cfg, "xiangqi").as_deref(), Some("stockfish"), "Stockfish does not play xiangqi");
    }

    /// Issue 452: only a program named in full, as the file dialog gives it, is ever started; a
    /// bare name is not looked up on PATH, and a relative path is not read from the home folder.
    #[test]
    fn only_a_chosen_program_is_added() {
        for name in ["sh", "cmd.exe", "bin/sh", "~/.local/bin/x"] {
            let said = add(Family::Chess, std::path::Path::new(name)).unwrap_err();
            assert_eq!(said, i18n::tr("engines.no_file", &[("path", name)]), "{name} was started");
        }
    }

    /// A fake UCI engine on a path plays a legal move, given back as the seam's entry.
    #[cfg(unix)]
    #[test]
    fn an_engine_plays_a_side() {
        let d = std::env::temp_dir().join(format!("bragd-gui-engine-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = bragd_engines::fake_program(&d, "fake", "while read l; do case \"$l\" in uci) echo 'id name Fake 1'; echo 'option name Skill Level type spin default 20 min 0 max 20'; echo uciok;; go*) echo 'info depth 3 score cp 20 pv e7e5'; echo 'bestmove e7e5';; quit) exit 0;; esac; done");
        let mut cfg = Config::default();
        cfg.engines.added.insert("fake".into(), "chess".into());
        cfg.engines.paths.insert("fake".into(), p.display().to_string());
        let held = Held::default();
        let m = engine_move(&cfg, &held, "chess", None, &["e2e4".into()], Some("fake"), 100, Some(3)).unwrap();
        assert_eq!((m.entry.as_str(), m.notation.as_str()), ("e7e5", "e5"));
        // The same engine refuses a Variant it has no UCI_Variant for.
        assert!(engine_move(&cfg, &held, "seirawan", None, &[], Some("fake"), 100, None).is_err());
        // Its move must be legal: after 1. e4 e5 it is White's turn, and e7e5 is not a move.
        assert!(engine_move(&cfg, &held, "chess", None, &["e2e4".into(), "e7e5".into()], Some("fake"), 100, None).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Issue 490: a move asked of another engine (a new Game, or Play left and opened again)
    /// does not wait behind one still thinking; that one is stopped. So is one Play left.
    #[cfg(unix)]
    #[test]
    fn a_newer_move_stops_the_one_thinking() {
        use std::sync::{Arc, mpsc};
        let d = std::env::temp_dir().join(format!("bragd-gui-engine-stop-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let thinking = d.join("thinking");
        // Thinks until told to stop; says when it began.
        let slow = bragd_engines::fake_program(&d, "slow", &format!("while read l; do case \"$l\" in uci) echo 'id name Slow 1'; echo uciok;; go*) touch '{}';; stop) echo 'bestmove e7e5';; quit) exit 0;; esac; done", thinking.display()));
        let quick = bragd_engines::fake_program(&d, "quick", "while read l; do case \"$l\" in uci) echo 'id name Quick 1'; echo uciok;; go*) echo 'bestmove e7e5';; quit) exit 0;; esac; done");
        let mut cfg = Config::default();
        for (k, p) in [("slow", &slow), ("quick", &quick)] {
            cfg.engines.added.insert(k.into(), "chess".into());
            cfg.engines.paths.insert(k.into(), p.display().to_string());
        }
        let (cfg, held) = (Arc::new(cfg), Arc::new(Held::default()));
        let ask = |key: &'static str| {
            let (cfg, held, (said, heard)) = (cfg.clone(), held.clone(), mpsc::channel());
            std::thread::spawn(move || said.send(engine_move(&cfg, &held, "chess", None, &["e2e4".into()], Some(key), 60_000, None)));
            heard
        };
        let wait_thinking = || {
            for _ in 0..400 {
                if thinking.exists() {
                    return std::fs::remove_file(&thinking).unwrap();
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("the slow engine never began");
        };
        // Time limits here only guard against a hang: the slow engine thinks for 60 s.
        let guard = std::time::Duration::from_secs(20);
        let first = ask("slow");
        wait_thinking();
        let second = ask("quick");
        // Issue 586: a stopped move says so in the reader's language.
        assert_eq!(first.recv_timeout(guard).expect("the first move was not stopped").err(), Some(i18n::tr("engines.stopped", &[])));
        assert_eq!(second.recv_timeout(guard).expect("the second move waited").unwrap().entry, "e7e5");
        let third = ask("slow");
        wait_thinking();
        stop_move(&held);
        assert_eq!(third.recv_timeout(guard).expect("leaving Play did not stop the move").err(), Some(i18n::tr("engines.stopped", &[])));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
