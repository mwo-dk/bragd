//! The Helper's `state.json`: today's form is the one committed for its version, and every
//! committed version reads with today's code and keeps its jobs and Sources
//! (`docs/reference/file-formats.md`).

use std::collections::BTreeSet;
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

/// Every variant of `T`, as serde names them: from the error for a variant it does not have.
fn variants<T: serde::de::DeserializeOwned>(probe: serde_json::Value) -> BTreeSet<String> {
    let e = serde_json::from_value::<T>(probe).err().expect("no such variant").to_string();
    let expected = &e[e.find("expected").unwrap_or_else(|| panic!("{e}"))..];
    expected.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

/// The enums a job holds: each as serde names its variants, with the variants `jobs` use.
fn enums(jobs: &[serde_json::Value]) -> [(&'static str, BTreeSet<String>, BTreeSet<String>); 4] {
    use bragd_engines::{Limit, matches::Kind};
    use bragd_positions::queue::Per;
    let unknown = || serde_json::json!({ "kind": "?" });
    // An externally tagged variant is an object with one key, its name.
    let key = |v: &serde_json::Value| v.as_object().and_then(|o| o.keys().next().cloned());
    let used = |f: &dyn Fn(&serde_json::Value) -> Option<String>| jobs.iter().filter_map(f).collect::<BTreeSet<_>>();
    let pers = |v: &serde_json::Value| key(&v["job"]["per"]).or_else(|| key(&v["per"]));
    [
        ("Work", variants::<Work>(unknown()), used(&|v| v["kind"].as_str().map(str::to_string))),
        ("Kind", variants::<Kind>(unknown()), used(&|v| v["setup"]["kind"]["kind"].as_str().map(str::to_string))),
        ("Limit", variants::<Limit>(serde_json::json!("?")), used(&|v| key(&v["setup"]["limit"]))),
        ("Per", variants::<Per>(serde_json::json!("?")), used(&pers)),
    ]
}

/// Jobs that between them hold every kind, every variant of the enums inside them, and every
/// field set (no `None`), so the snapshot holds all of them.
fn every_kind() -> Vec<Work> {
    use bragd_engines::Limit;
    use bragd_engines::matches::{Kind, Setup, TimeControl};
    use bragd_helper::analysis::Chosen;
    use bragd_positions::queue::{Job, Per, Spot};
    let p = |s: &str| PathBuf::from(s);
    let s = |s: &str| s.to_string();
    let setup = |kind, limit| Setup { variant: s("chess"), engines: vec![s("a"), s("b")], kind, rounds: 1, limit, clock: Some(TimeControl { base_ms: 60_000, inc_ms: 1000, moves: Some(40) }), parallel: 2, book: Some(p("/b.bin")), book_depth: 8, adjudication: Default::default(), library: p("/m.bragd"), seed: 7 };
    let job = Job { family: s("chess"), variant: s("chess"), engine: s("stockfish"), min_version: Some(s("Stockfish 17")), per: Per::Depth(20), spots: vec![Spot { key: 1, setup: s("8/8/8/8/8/8/8/8 w - - 0 1"), moves: vec![s("e4")], count: 3 }], low: true, about: s("Slice") };
    vec![
        Work::Import { path: p("/g.pgn"), library: p("/l.bragd"), source: s("mine") },
        Work::Dedupe { library: p("/l.bragd") },
        Work::Export { library: p("/l.bragd"), to: p("/o.pgn") },
        Work::Fetch { source: s("twic") },
        Work::FetchGame { source: s("lichess"), game: s("abcd1234") },
        Work::Strip { source: s("twic"), dry_run: true },
        Work::Prune { library: p("/l.bragd"), dry_run: false },
        Work::Match { setup: setup(Kind::RoundRobin, Limit::Time(100)) },
        Work::Match { setup: setup(Kind::Gauntlet, Limit::Depth(12)) },
        Work::Match { setup: setup(Kind::Sprt { elo0: 0.0, elo1: 5.0, alpha: 0.05, beta: 0.05 }, Limit::Nodes(10_000)) },
        Work::Match { setup: setup(Kind::Gauntlet, Limit::Clock { own: 60_000, other: 59_000, inc: 1000, to_go: Some(40), first: true }) },
        Work::Analyse { job },
        Work::Translate { text: s("Good move"), language: s("da-DK") },
        Work::Commentary { family: s("chess"), variant: s("chess"), key: 1, mv: s("e4"), language: s("da-DK"), facts: s("{}") },
        Work::SliceCommentary { library: p("/l.bragd"), slice: s("Mine"), family: s("chess"), language: s("da-DK") },
        Work::SliceAnalyse { library: p("/l.bragd"), slice: s("Mine"), family: s("chess"), engines: vec![Chosen { engine: s("stockfish"), min_version: s("Stockfish 17") }], per: Per::Millis(500), top: 1000 },
        Work::UrTable { variant: s("ur") },
    ]
}

/// An older Bragd sets aside a `state.json` holding a kind it does not know, so a new kind, a
/// new variant of an enum inside a job, or a new field is a new version, which that Bragd
/// refuses and leaves as it is. The variants come from serde, not from a list kept here.
#[test]
fn every_kind_of_job_is_in_the_committed_format() {
    let jobs: Vec<_> = every_kind()
        .iter()
        .map(|w| {
            let v = serde_json::to_value(w).unwrap();
            assert_eq!(&serde_json::from_value::<Work>(v.clone()).unwrap(), w, "reads back");
            v
        })
        .collect();
    let mut text = String::new();
    for (name, all, used) in enums(&jobs) {
        assert_eq!(used, all, "every_kind() has a job with each variant of {name}");
        text += &format!("{name}: {}\n", all.into_iter().collect::<Vec<_>>().join(" "));
    }
    let lines: BTreeSet<String> = jobs.iter().flat_map(|v| format::shape(v).lines().map(|l| format!("{} {l}\n", v["kind"].as_str().unwrap())).collect::<Vec<_>>()).collect();
    text.extend(lines);
    format::snapshot("helper-state", FORMAT.version(), "work.txt", &text);
}
