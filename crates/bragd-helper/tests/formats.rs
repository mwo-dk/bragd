//! The Helper's `state.json`: today's form is the one committed for its version, and every
//! committed version reads with today's code and keeps its jobs and Sources
//! (`docs/reference/file-formats.md`).

use std::path::PathBuf;

use bragd_core::format;
use bragd_helper::jobs::{FORMAT, State, Status, Work};

fn dir(name: &str) -> PathBuf {
    let d = bragd_core::dirs::home_dir().unwrap().join(format!("bragd-helper-formats-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The jobs and Sources every fixture holds, as JSON a user's Helper could have written.
const SAMPLE: &str = r#"{
  "next_id": 3,
  "jobs": [
    { "id": 1, "work": { "kind": "fetch", "source": "twic" }, "status": "done", "done": 2048, "total": 2048, "error": null, "resumed": 1, "report": { "files": [], "removed": [], "library": null, "short": [{ "file": "twic1601g.zip", "read": 2047, "unread": 1, "missing": 0, "capped": false, "error": "invalid checksum" }], "again": true } },
    { "id": 2, "work": { "kind": "import", "path": "/home/anna/games.pgn", "library": "/home/anna/main.bragd", "source": "mine" }, "status": "failed", "done": 10, "total": null, "error": "no such file", "resumed": 0, "report": null }
  ],
  "sources": {
    "twic": {
      "options": { "enabled": true, "schedule": "weekly", "only_unmetered": true, "disk_cap": 1000000000, "max_download": null, "url": "", "routes": [{ "strip": { "min_rating": 2200 }, "library": "main" }], "after_import": "strip" },
      "memo": { "last_fetch": 1800000000, "last_try": 1800000000, "last_issue": 1600, "short": [{ "file": "twic1601g.zip", "read": 2047, "unread": 1, "missing": 0, "capped": false, "error": "invalid checksum" }], "short_tries": 1 }
    }
  }
}"#;

/// `state.json` read as the Helper reads it.
fn load(text: &str, name: &str) -> (State, bool) {
    let p = dir(name).join("state.json");
    std::fs::write(&p, text).unwrap();
    let st = State::load(&p);
    assert!(p.exists(), "{name}: set aside as broken");
    st
}

#[test]
fn the_current_format_is_the_one_committed() {
    let (st, keep) = load(SAMPLE, "current");
    assert!(keep);
    let text = String::from_utf8(st.to_json()).unwrap();
    format::snapshot("helper-state", FORMAT.version(), "state.json", &text);
    format::snapshot("helper-state", FORMAT.version(), "shape.txt", &format::shape(&serde_json::from_str(&text).unwrap()));
}

#[test]
fn every_committed_version_keeps_its_jobs_and_sources() {
    let all = format::versions("helper-state");
    assert_eq!(all.last().map(|v| v.0), Some(FORMAT.version()), "the current version has no fixture");
    for (v, fixture) in all {
        let (st, keep) = load(&std::fs::read_to_string(fixture.join("state.json")).unwrap(), &format!("v{v}"));
        assert!(keep, "v{v}");
        assert_eq!(st.next_id, 3, "v{v}");
        let jobs: Vec<_> = st.jobs.iter().map(|j| (j.id, j.status, j.done, j.total, j.error.clone(), j.resumed)).collect();
        assert_eq!(jobs, [(1, Status::Done, 2048, Some(2048), None, 1), (2, Status::Failed, 10, None, Some("no such file".into()), 0)], "v{v}");
        assert_eq!(st.jobs[0].work, Work::Fetch { source: "twic".into() }, "v{v}");
        let twic = &st.sources["twic"];
        let o = twic.options.as_ref().unwrap();
        assert!(o.enabled && o.only_unmetered, "v{v}");
        assert_eq!((o.disk_cap, o.routes[0].library.as_str(), o.routes[0].strip.as_ref().and_then(|s| s.min_rating)), (Some(1_000_000_000), "main", Some(2200)), "v{v}");
        assert_eq!((twic.memo.last_fetch, twic.memo.last_issue), (Some(1_800_000_000), Some(1600)), "v{v}");
        let report = st.jobs[0].report.as_ref().unwrap();
        assert!(report.again && report.short == twic.memo.short, "v{v}");
        assert_eq!((twic.memo.short[0].read, twic.memo.short[0].unread, twic.memo.short_tries), (2047, 1, 1), "v{v}");
    }
}

#[test]
fn a_state_from_a_newer_bragd_is_left_as_it_is() {
    let newer = format!(r#"{{"format":{},"next_id":9}}"#, FORMAT.version() + 1);
    let (st, keep) = load(&newer, "newer");
    assert!(!keep);
    assert_eq!(st.next_id, 0);
}

/// One job of every kind, each field set, so the snapshot holds every kind and its fields. A
/// new kind does not compile until it is here and in `work.txt`'s next version.
fn every_kind() -> Vec<Work> {
    use bragd_engines::matches::{Kind, Setup};
    use bragd_helper::analysis::Chosen;
    use bragd_positions::queue::{Job, Per, Spot};
    let p = |s: &str| PathBuf::from(s);
    let s = |s: &str| s.to_string();
    let setup = Setup { variant: s("chess"), engines: vec![s("a"), s("b")], kind: Kind::Gauntlet, rounds: 1, limit: bragd_engines::Limit::Time(100), clock: None, parallel: 2, book: Some(p("/b.bin")), book_depth: 8, adjudication: Default::default(), library: p("/m.bragd"), seed: 7 };
    let job = Job { family: s("chess"), variant: s("chess"), engine: s("stockfish"), min_version: Some(s("Stockfish 17")), per: Per::Depth(20), spots: vec![Spot { key: 1, setup: s("8/8/8/8/8/8/8/8 w - - 0 1"), moves: vec![s("e4")], count: 3 }], low: true, about: s("Slice") };
    let all = vec![
        Work::Import { path: p("/g.pgn"), library: p("/l.bragd"), source: s("mine") },
        Work::Dedupe { library: p("/l.bragd") },
        Work::Export { library: p("/l.bragd"), to: p("/o.pgn") },
        Work::Fetch { source: s("twic") },
        Work::FetchGame { source: s("lichess"), game: s("abcd1234") },
        Work::Strip { source: s("twic"), dry_run: true },
        Work::Prune { library: p("/l.bragd"), dry_run: false },
        Work::Match { setup },
        Work::Analyse { job },
        Work::Translate { text: s("Good move"), language: s("da-DK") },
        Work::Commentary { family: s("chess"), variant: s("chess"), key: 1, mv: s("e4"), language: s("da-DK"), facts: s("{}") },
        Work::SliceCommentary { library: p("/l.bragd"), slice: s("Mine"), family: s("chess"), language: s("da-DK") },
        Work::SliceAnalyse { library: p("/l.bragd"), slice: s("Mine"), family: s("chess"), engines: vec![Chosen { engine: s("stockfish"), min_version: s("Stockfish 17") }], per: Per::Millis(500), top: 1000 },
        Work::UrTable { variant: s("ur") },
    ];
    // No wildcard: a new kind stops this compiling, and one left out of `all` fails below.
    let index = |w: &Work| match w {
        Work::Import { .. } => 0,
        Work::Dedupe { .. } => 1,
        Work::Export { .. } => 2,
        Work::Fetch { .. } => 3,
        Work::FetchGame { .. } => 4,
        Work::Strip { .. } => 5,
        Work::Prune { .. } => 6,
        Work::Match { .. } => 7,
        Work::Analyse { .. } => 8,
        Work::Translate { .. } => 9,
        Work::Commentary { .. } => 10,
        Work::SliceCommentary { .. } => 11,
        Work::SliceAnalyse { .. } => 12,
        Work::UrTable { .. } => 13,
    };
    assert_eq!(all.iter().map(index).collect::<Vec<_>>(), (0..all.len()).collect::<Vec<_>>(), "every kind once, in order");
    all
}

/// An older Bragd sets aside a `state.json` holding a kind it does not know, so a new kind (or a
/// field) is a new version, which that Bragd refuses and leaves as it is.
#[test]
fn every_kind_of_job_is_in_the_committed_format() {
    let text: String = every_kind()
        .iter()
        .map(|w| {
            let v = serde_json::to_value(w).unwrap();
            assert_eq!(&serde_json::from_value::<Work>(v.clone()).unwrap(), w, "reads back");
            let kind = v["kind"].as_str().unwrap().to_string();
            format::shape(&v).lines().map(|l| format!("{kind} {l}\n")).collect::<String>()
        })
        .collect();
    format::snapshot("helper-state", FORMAT.version(), "work.txt", &text);
}
