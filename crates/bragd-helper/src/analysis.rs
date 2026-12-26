//! Background analysis: a job of positions (`bragd_positions::queue::Job`) put to its Engine,
//! the most frequent first, each result merged into the Position store. Positions the store
//! already answers well enough are skipped, so a job stopped and started again goes on where
//! it was. Several engines run at once, each on one thread, as engine matches play their Games
//! (`bragd_engines::matches::run`). The Helper runs these jobs on a worker of their own
//! (`Jobs::work_analysis`), inside the limits of `[analysis]`.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use bragd_core::config::Config;
use bragd_engines::local;
use bragd_engines::seam::{self, Notation};
use bragd_engines::session::Analysis;
use bragd_engines::{Limit, Session, think};
use bragd_library::slice::Frequent;
use bragd_positions::queue::{Job, Per, Spot};
use bragd_positions::{Edition, Evaluation, Second, Store};
use serde::{Deserialize, Serialize};

/// An engine started for a job: its session, how it writes moves, and its Edition.
pub struct Started {
    pub session: Box<dyn Session>,
    pub notation: Notation,
    pub edition: Edition,
}

/// How far a job is: positions done (analysed, or answered already) of all, and an estimate of
/// the seconds left, once one was analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub left: Option<u64>,
}

pub struct Run<'a> {
    pub job: &'a Job,
    /// The Position store's file.
    pub store: &'a Path,
    /// Engines at once.
    pub engines: usize,
    /// Starts one engine; called on each engine's own thread.
    pub start: &'a (dyn Fn() -> Result<Started, String> + Sync),
    /// Asked before each position: waits while the limits hold the job back; true to stop.
    pub gate: &'a (dyn Fn() -> bool + Sync),
    pub stop: &'a (dyn Fn() -> bool + Sync),
    pub progress: &'a (dyn Fn(Progress) + Sync),
}

/// Runs the job until every position is answered, `stop` or the gate says so, or an engine
/// fails (its error). The positions done.
pub fn run(r: &Run) -> Result<u64, String> {
    let job = r.job;
    let todo = Store::open(r.store).and_then(|s| s.unanswered(job)).map_err(|e| e.to_string())?;
    let total = job.spots.len() as u64;
    let done = AtomicU64::new(total - todo.len() as u64);
    (r.progress)(Progress { done: done.load(Ordering::SeqCst), total, left: None });
    if todo.is_empty() {
        return Ok(total);
    }
    let next = AtomicUsize::new(0);
    let analysed = AtomicU64::new(0);
    let error: Mutex<Option<String>> = Mutex::new(None);
    let failed = |e: String| *error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
    let begun = Instant::now();
    let limit = match job.per {
        Per::Depth(d) => Limit::Depth(d),
        Per::Millis(ms) => Limit::Time(ms),
    };
    let worker = || {
        // Each engine writes through a connection of its own: SQLite's lock (WAL, a busy
        // timeout) orders the writes, so no thread waits on another's commit while it thinks.
        let mut store = match Store::open(r.store) {
            Ok(s) => s,
            Err(e) => return failed(e.to_string()),
        };
        let mut engine = match (r.start)() {
            Ok(e) => e,
            Err(e) => return failed(e),
        };
        if !job.accepts(&engine.edition) {
            let min = job.min_version.clone().unwrap_or_default();
            return failed(bragd_core::i18n::tr("analysis.too_old", &[("edition", &engine.edition.version), ("min", &min)]));
        }
        loop {
            if error.lock().unwrap_or_else(|e| e.into_inner()).is_some() || (r.stop)() || (r.gate)() {
                return;
            }
            let Some(&i) = todo.get(next.fetch_add(1, Ordering::SeqCst)) else { return };
            let spot = &job.spots[i];
            let initial = Some(spot.setup.as_str()).filter(|s| !s.trim().is_empty());
            // A position the seam cannot put to this engine (a Game already over) has nothing
            // to analyse: it counts as done.
            if let Ok((p, _)) = seam::position(&job.variant, initial, &spot.moves, engine.notation) {
                // Two lines: the second choice is what tells an only move (`Annotation`'s !!).
                match think(&mut *engine.session, &p, limit, 2, r.stop, &mut |_| {}) {
                    Ok(a) => {
                        if let Some(e) = evaluation(job, spot.key, &engine.edition, &a)
                            && let Err(e) = store.put(&e)
                        {
                            return failed(e.to_string());
                        }
                    }
                    Err(_) if (r.stop)() => return,
                    Err(e) => return failed(e.to_string()),
                }
            }
            let n = analysed.fetch_add(1, Ordering::SeqCst) + 1;
            let d = done.fetch_add(1, Ordering::SeqCst) + 1;
            let per = begun.elapsed().as_secs_f64() / n as f64;
            (r.progress)(Progress { done: d, total, left: Some((per * (total - d) as f64).round() as u64) });
        }
    };
    std::thread::scope(|sc| {
        for _ in 0..r.engines.clamp(1, todo.len()) {
            sc.spawn(worker);
        }
    });
    match error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        Some(e) => Err(e),
        None => Ok(done.into_inner()),
    }
}

/// What the store keeps of `a`: its first line's score, depth and moves, and its second line
/// when it gave one. None when the engine gave no score.
fn evaluation(job: &Job, key: u64, edition: &Edition, a: &Analysis) -> Option<Evaluation> {
    let line = a.lines.first()?;
    let second = a.lines.get(1).and_then(|l| Some(Second { score: l.score?.into(), line: l.pv.join(" ") })).filter(|s| !s.line.is_empty());
    Some(Evaluation {
        family: job.family.clone(),
        variant: job.variant.clone(),
        key,
        edition: edition.clone(),
        score: line.score?.into(),
        depth: a.depth,
        line: line.pv.join(" "),
        time: bragd_core::fs::now() as i64,
        second,
    })
}

/// The hour of the day now, local time, 0 to 23.
#[cfg(unix)]
pub fn local_hour() -> u64 {
    let now = bragd_core::fs::now() as libc::time_t;
    // Safety: a plain struct the call fills in.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return bragd_core::fs::now() / 3600 % 24;
    }
    tm.tm_hour as u64
}

#[cfg(windows)]
pub fn local_hour() -> u64 {
    // Safety: a plain struct the call fills in.
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    u64::from(t.wHour)
}

#[cfg(not(any(unix, windows)))]
pub fn local_hour() -> u64 {
    bragd_core::fs::now() / 3600 % 24
}

/// One Engine chosen for a Slice job, with the oldest version that may answer (empty: any).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chosen {
    pub engine: String,
    #[serde(default)]
    pub min_version: String,
}

/// The jobs for `found`, a Slice's most frequent positions: one per Variant and chosen Engine
/// that plays it, each to `per`.
pub fn slice_jobs(cfg: &Config, name: &str, found: &[Frequent], engines: &[Chosen], per: Per) -> Vec<Job> {
    let mut variants: Vec<(&str, &str)> = found.iter().map(|f| (f.family.as_str(), f.variant.as_str())).collect();
    variants.sort_unstable();
    variants.dedup();
    let mut out = vec![];
    for (family, v) in variants {
        let spots: Vec<Spot> = found.iter().filter(|f| f.variant == v).map(|f| Spot { key: f.key, setup: f.setup.clone(), moves: f.moves.clone(), count: f.count }).collect();
        let plays = local::engines_for(cfg, v);
        for c in engines.iter().filter(|c| plays.contains(&c.engine)) {
            out.push(Job::new(family, v, &c.engine, Some(c.min_version.clone()), per, spots.clone(), false, name));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Slice's jobs: one per Variant and chosen Engine that plays it. `mine` is added for chess.
    #[test]
    fn a_slice_job_goes_only_to_engines_that_play_it() {
        let mut cfg = Config::default();
        cfg.engines.added.insert("mine".into(), "chess".into());
        let f = |family: &str, variant: &str, key: u64| Frequent { key, family: family.into(), variant: variant.into(), setup: String::new(), moves: vec![], count: 1 };
        let found = [f("chess", "chess", 1), f("draughts", "draughts", 2), f("chess", "chess", 3), f("go", "go-9", 4)];
        let chosen = |k: &str| Chosen { engine: k.into(), min_version: String::new() };
        let jobs = slice_jobs(&cfg, "S", &found, &[chosen("mine"), chosen("scan")], Per::Depth(9));
        assert_eq!(jobs.iter().map(|j| (j.variant.as_str(), j.engine.as_str(), j.spots.len())).collect::<Vec<_>>(), [("chess", "mine", 2), ("draughts", "scan", 1)]);
    }
    use bragd_engines::Score;
    use bragd_engines::session::Line;

    #[test]
    fn a_result_is_kept_from_its_first_line() {
        let job = Job::new("chess", "chess", "stockfish", None, Per::Depth(10), vec![], false, "");
        let ed = Edition { engine: "stockfish".into(), version: "Stockfish 17.1".into(), network: None, image: None };
        let a = Analysis { depth: 12, lines: vec![Line { score: Some(Score::Mate(-3)), pv: vec!["e2e4".into(), "e7e5".into()] }, Line { score: Some(Score::Cp(20)), pv: vec!["d2d4".into()] }], ..Default::default() };
        let e = evaluation(&job, 9, &ed, &a).unwrap();
        assert_eq!((e.key, e.depth, e.score, e.line.as_str()), (9, 12, bragd_positions::Score::Mate(-3), "e2e4 e7e5"));
        assert_eq!(e.second, Some(Second { score: bragd_positions::Score::Cp(20), line: "d2d4".into() }));
        assert!(evaluation(&job, 9, &ed, &Analysis::default()).is_none());
    }

    /// An engine that answers every position at once, at depth 20.
    struct Quick(bragd_engines::About, bool);

    impl Session for Quick {
        fn about(&self) -> &bragd_engines::About {
            &self.0
        }
        fn set_option(&mut self, _: &str, _: &str) -> std::io::Result<()> {
            Ok(())
        }
        fn set_position(&mut self, _: &bragd_engines::Position) -> std::io::Result<()> {
            Ok(())
        }
        fn new_game(&mut self) -> std::io::Result<()> {
            Ok(())
        }
        fn go(&mut self, _: Limit, _: u32) -> std::io::Result<()> {
            self.1 = false;
            Ok(())
        }
        fn next(&mut self, _: std::time::Duration) -> std::io::Result<Option<bragd_engines::Event>> {
            self.1 = !self.1;
            Ok(Some(if self.1 {
                bragd_engines::Event::Info(bragd_engines::Info { depth: Some(20), line: 1, score: Some(Score::Cp(15)), pv: vec!["e2e4".into()], ..Default::default() })
            } else {
                bragd_engines::Event::Best(bragd_engines::Best { mv: Some("e2e4".into()), ponder: None })
            }))
        }
        fn stop(&mut self) -> std::io::Result<()> {
            Ok(())
        }
        fn quit(&mut self) {}
    }

    #[test]
    fn engines_at_once_each_write_every_answer_and_answered_spots_are_skipped() {
        let dir = std::env::temp_dir().join(format!("bragd-analysis-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("positions.sqlite");
        let ed = Edition { engine: "stockfish".into(), version: "Stockfish 17.1".into(), network: None, image: None };
        let spots = (1..=40).map(|k| bragd_positions::queue::Spot { key: k, setup: String::new(), moves: vec![], count: 1 }).collect();
        let job = Job::new("chess", "chess", "stockfish", None, Per::Depth(20), spots, false, "");
        // One answered already: never put to an engine.
        Store::open(&path).unwrap().put(&Evaluation { family: "chess".into(), variant: "chess".into(), key: 7, edition: ed.clone(), score: bragd_positions::Score::Cp(1), depth: 30, line: "d2d4".into(), time: 1, second: None }).unwrap();
        let analysed = AtomicU64::new(0);
        let start = || Ok(Started { session: Box::new(Quick(bragd_engines::About { name: "Stockfish 17.1".into(), options: vec![] }, false)), notation: Notation::Wire, edition: ed.clone() });
        let progress = |p: Progress| {
            if p.left.is_some() {
                analysed.fetch_add(1, Ordering::SeqCst);
            }
        };
        let done = run(&Run { job: &job, store: &path, engines: 4, start: &start, gate: &|| false, stop: &|| false, progress: &progress }).unwrap();
        assert_eq!((done, analysed.into_inner()), (40, 39));
        let s = Store::open(&path).unwrap();
        assert!(s.unanswered(&job).unwrap().is_empty());
        assert_eq!(s.shown("chess", "chess", 7, "stockfish").unwrap().unwrap().line, "d2d4", "the answered spot was left alone");
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_local_hour_is_an_hour() {
        assert!(local_hour() < 24);
    }
}
