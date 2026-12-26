//! The window's line to the Helper (`bragd_helper::helper`): dialled, and the Helper started
//! when none runs, from the `bragd-helper` program beside this one (`helper::program`). Every
//! request goes over the one line; a line that broke (the Helper left, or restarted for new
//! settings) is dialled again once. Also here: the Helper's status and its jobs as the sidebar
//! footer and the Jobs page draw them, every text made here.

use std::io;
use std::sync::{Condvar, Mutex};

use crate::lock;
use std::time::{Duration, Instant};

use bragd_core::t;
use bragd_helper::disk;
use bragd_helper::helper::{self, Conn, Reply, Request};
use bragd_helper::jobs::{Job, Report, Status, Work};
use bragd_helper::sources::Short;
use serde::Serialize;

/// How long a window waits before it tries again to reach a Helper that did not answer.
const RETRY: Duration = Duration::from_secs(30);

/// How long a request waits for another request's dial before it hears the Helper is being
/// reached: long enough for a Helper that restarts, short enough not to stall the window.
const WAIT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Link {
    conn: Mutex<Option<Conn>>,
    /// True while one request dials, so only one does; `dialled` wakes those waiting for it.
    dialing: Mutex<bool>,
    dialled: Condvar,
    /// The last failure to reach it, and when.
    failed: Mutex<Option<(Instant, String)>>,
}

impl Link {
    /// One request, one reply; the Helper's own refusals come back as errors.
    pub fn ask(&self, request: &Request) -> Result<Reply, String> {
        self.ask_by(request, WAIT, || {
            let program = helper::program();
            program.as_ref().map_err(|e| io::Error::new(e.kind(), e.to_string())).and_then(|p| helper::connect_or_start(p)).map_err(|e| unreachable(program.as_deref().ok(), &e))
        })
    }

    /// `ask`, the line dialled by `dial`. The dial (up to 15 s while the Helper starts) holds
    /// no lock the other requests wait on: asked meanwhile, they wait for it at most `wait`,
    /// then hear that it is being reached.
    fn ask_by(&self, request: &Request, wait: Duration, dial: impl Fn() -> Result<Conn, String>) -> Result<Reply, String> {
        let mut broke = false;
        loop {
            {
                let mut conn = lock(&self.conn);
                if let Some(c) = conn.as_mut() {
                    match c.ask(request) {
                        Ok(Reply::Error { error }) => return Err(error),
                        Ok(reply) => return Ok(reply),
                        // The line broke: dial again, once.
                        Err(_) if broke => {
                            *conn = None;
                            return Err(t!("helper.lost"));
                        }
                        Err(_) => (*conn, broke) = (None, true),
                    }
                    continue;
                }
            }
            if let Some((at, e)) = &*lock(&self.failed)
                && at.elapsed() < RETRY
            {
                return Err(e.clone());
            }
            let _dialing = {
                let mut dialing = lock(&self.dialing);
                if *dialing {
                    let (_held, waited) = self.dialled.wait_timeout_while(dialing, wait, |d| *d).unwrap_or_else(|e| e.into_inner());
                    if waited.timed_out() {
                        return Err(t!("helper.connecting"));
                    }
                    // That dial ended: its line, or its failure, is there to see.
                    continue;
                }
                *dialing = true;
                Dialing(self)
            };
            if lock(&self.conn).is_some() {
                // Another request dialled while this one looked.
                continue;
            }
            match dial() {
                Ok(c) => {
                    *lock(&self.conn) = Some(c);
                    *lock(&self.failed) = None;
                }
                Err(e) => {
                    *lock(&self.failed) = Some((Instant::now(), e.clone()));
                    return Err(e);
                }
            }
        }
    }

    /// One slow request (it waits on the network) on a line of its own, so the window's other
    /// requests do not wait behind it.
    pub fn ask_alone(&self, request: &Request) -> Result<Reply, String> {
        let program = helper::program().map_err(|e| unreachable(None, &e))?;
        match helper::connect_or_start(&program).and_then(|mut c| c.ask(request)) {
            Ok(Reply::Error { error }) => Err(error),
            Ok(reply) => Ok(reply),
            Err(_) => Err(t!("helper.lost")),
        }
    }

    /// Forgets the last failure, so the next request dials at once.
    pub fn retry(&self) {
        *lock(&self.failed) = None;
    }

    /// Starts a job by `request`: its id.
    pub fn start(&self, request: &Request) -> Result<u64, String> {
        match self.ask(request)? {
            Reply::Started { id } => Ok(id),
            _ => Err(t!("helper.odd_reply")),
        }
    }

    pub fn jobs(&self) -> Result<Vec<Job>, String> {
        match self.ask(&Request::Jobs)? {
            Reply::Jobs { jobs } => Ok(jobs),
            _ => Err(t!("helper.odd_reply")),
        }
    }
}

/// One request's dial, given up when dropped, even by a panic, waking those waiting for it.
struct Dialing<'a>(&'a Link);

impl Drop for Dialing<'_> {
    fn drop(&mut self) {
        *lock(&self.0.dialing) = false;
        self.0.dialled.notify_all();
    }
}

/// The Helper as the sidebar footer and the Jobs page show it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperView {
    pub on: bool,
    /// Why it could not be reached; empty when it was.
    pub error: String,
    /// One line for the footer: idle, N jobs, paused on the battery, or out of reach.
    pub line: String,
    pub paused: bool,
    pub active: usize,
    /// How far the running job is, 0 to 1, when that is known.
    pub progress: Option<f64>,
    /// Newest first.
    pub jobs: Vec<JobView>,
    /// The disk limits crossed, as texts.
    pub notices: Vec<String>,
    /// Why background analysis waits (its hours, the battery); empty when it does not.
    pub analysis_waits: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: u64,
    pub what: String,
    pub status: Status,
    pub status_text: String,
    pub progress: Option<f64>,
    /// `1,234 of 5,000`, or `1,234` when the total is not known.
    pub count: String,
    pub error: String,
    /// What a Strip or Prune job did or would do, or what an import or a fetch could not read.
    pub report: String,
    /// Not every Game came in: `report` says why.
    pub short: bool,
    /// Queued or running: it can be cancelled.
    pub live: bool,
    /// Background analysis (`Work::Analyse`): the Jobs page lists it apart.
    pub analysis: bool,
}

/// Why the Helper could not be reached, in words a user can act on: a program that is not
/// there is named, with what to do; any other failure keeps the system's own words.
fn unreachable(program: Option<&std::path::Path>, e: &io::Error) -> String {
    match program {
        Some(p) if !p.is_file() => t!("helper.missing", "path" => p.display()),
        _ => t!("helper.unreachable", "why" => e),
    }
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// What a job does, in words.
pub fn what(work: &Work) -> String {
    match work {
        Work::Import { path, library, .. } => t!("job.import", "file" => file_name(path), "library" => file_name(library)),
        Work::Dedupe { library } => t!("job.dedupe", "library" => file_name(library)),
        Work::Export { library, .. } => t!("job.export", "library" => file_name(library)),
        Work::Fetch { source } => t!("job.fetch", "source" => source),
        Work::FetchGame { source, game } => t!("job.fetch_game", "game" => game, "source" => source),
        Work::Strip { source, dry_run: true } => t!("job.strip_preview", "source" => source),
        Work::Strip { source, .. } => t!("job.strip", "source" => source),
        Work::Prune { library, dry_run: true } => t!("job.prune_preview", "library" => file_name(library)),
        Work::Prune { library, .. } => t!("job.prune", "library" => file_name(library)),
        Work::Analyse { job } => t!(if job.low { "job.analyse_game" } else { "job.analyse" }, "about" => job.about, "engine" => engine_name(&job.engine)),
        Work::Translate { language, .. } => t!("job.translate", "language" => bragd_core::i18n::find(language).map_or(language.as_str(), |l| l.name)),
        Work::Commentary { language, .. } => t!("job.commentary", "language" => bragd_core::i18n::find(language).map_or(language.as_str(), |l| l.name)),
        Work::SliceCommentary { slice, language, .. } => t!("job.slice_commentary", "slice" => slice, "language" => bragd_core::i18n::find(language).map_or(language.as_str(), |l| l.name)),
        Work::SliceAnalyse { slice, .. } => t!("job.slice_analyse", "slice" => slice),
        Work::UrTable { variant } => t!("job.ur_table", "variant" => t!(&format!("variant.{variant}"))),
        Work::Match { setup } => t!("job.match", "engines" => setup.engines.iter().map(|k| bragd_engines::known::known(k).map_or(k.as_str(), |k| k.name)).collect::<Vec<_>>().join(" – ")),
    }
}

fn engine_name(key: &str) -> String {
    bragd_engines::known::known(key).map_or_else(|| key.to_string(), |k| k.name.to_string())
}

/// An estimate of the time left, in words: minutes, or hours from two hours on.
pub fn left(secs: u64) -> String {
    let minutes = secs.div_ceil(60).max(1);
    if minutes < 120 { bragd_core::tn!("job.left_minutes", minutes) } else { bragd_core::tn!("job.left_hours", minutes.div_ceil(60)) }
}

/// What a Strip or Prune job did, or would do, in words.
pub fn report(r: &Report) -> String {
    let mut out = vec![];
    if !r.files.is_empty() {
        let (kept, stripped) = r.files.iter().fold((0, 0), |(k, s), f| (k + f.kept, s + f.stripped));
        let before: u64 = r.files.iter().map(|f| f.bytes_before).sum();
        let after: u64 = r.files.iter().map(|f| f.bytes_after).sum();
        out.push(t!("job.report_files", "files" => r.files.len(), "kept" => kept, "stripped" => stripped, "before" => bragd_core::i18n::bytes(before), "after" => bragd_core::i18n::bytes(after)));
    }
    if !r.removed.is_empty() {
        let bytes: u64 = r.removed.iter().map(|(_, b)| b).sum();
        out.push(t!("job.report_removed", "files" => r.removed.len(), "bytes" => bragd_core::i18n::bytes(bytes)));
    }
    if let Some(l) = &r.library {
        out.push(t!("job.report_library", "games" => l.games, "of" => l.of, "bytes" => bragd_core::i18n::bytes(l.bytes)));
    }
    if out.is_empty() {
        out.push(t!("job.report_nothing"));
    }
    out.join(" ")
}

/// Which Games of some files did not come in and why, a file a line, in the words an opened
/// file's page has.
pub fn short_text(short: &[Short]) -> String {
    let line = |s: &Short| {
        let mut out = vec![t!("job.short_read", "file" => s.file, "games" => s.read)];
        if s.unread > 0 {
            out.push(t!("db.unread", "games" => s.unread));
        }
        if s.missing > 0 {
            out.push(t!("db.cut", "games" => s.missing));
        }
        if s.capped {
            out.push(t!("db.capped", "games" => s.read + s.unread));
        }
        if let Some(e) = &s.error {
            out.push(t!("db.read_error", "why" => e.trim_end_matches('.')) + ".");
        }
        if s.missing == 0 && (s.capped || s.error.is_some()) {
            out.push(t!("db.more_unknown"));
        }
        out.join(" ")
    };
    short.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// `short_text` of a Source's fetch, and whether its next one asks for what is missing.
pub fn short_fetch(short: &[Short], again: bool) -> String {
    format!("{}\n{}", short_text(short), t!(if again { "source.short_again" } else { "source.short_over" }))
}

fn fraction(j: &Job) -> Option<f64> {
    j.total.filter(|&t| t > 0).map(|t| (j.done as f64 / t as f64).clamp(0.0, 1.0))
}

pub fn job_view(j: &Job) -> JobView {
    let short = j.status == Status::Done && j.report.as_ref().is_some_and(|r| !r.short.is_empty());
    let status_text = if short { t!("job.status.short") } else { t!(&format!("job.status.{}", serde_json::to_value(j.status).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default())) };
    JobView {
        id: j.id,
        // Background analysis shows under its own heading, which its jobs need not repeat.
        what: match &j.work {
            Work::Analyse { job } => t!(if job.low { "job.analyse_game_short" } else { "job.analyse_short" }, "about" => job.about, "engine" => engine_name(&job.engine)),
            w => what(w),
        },
        status: j.status,
        status_text,
        progress: fraction(j),
        count: match j.total {
            Some(t) => t!("job.count_of", "done" => j.done, "total" => t),
            None => t!("job.count", "done" => j.done),
        },
        error: j.error.clone().unwrap_or_default(),
        report: match (&j.work, &j.report) {
            // A match's standings are on its Engine matches page.
            (Work::Match { .. }, _) => String::new(),
            (Work::Analyse { .. }, Some(Report { left: Some(secs), .. })) if j.status == Status::Running => left(*secs),
            (Work::Analyse { .. }, _) => String::new(),
            // How many analysis jobs the count queued, or why none.
            (Work::SliceAnalyse { .. }, Some(Report { queued: Some(0), .. })) => t!("background.no_positions"),
            (Work::SliceAnalyse { .. }, Some(Report { queued: Some(n), .. })) => t!("background.jobs_queued", "count" => n),
            (Work::Fetch { .. }, Some(r)) if short => short_fetch(&r.short, r.again),
            (_, Some(r)) if short => short_text(&r.short),
            (Work::Import { .. } | Work::Fetch { .. } | Work::FetchGame { .. }, _) => String::new(),
            (_, r) => r.as_ref().map(report).unwrap_or_default(),
        },
        short,
        live: matches!(j.status, Status::Queued | Status::Running),
        analysis: matches!(j.work, Work::Analyse { .. }),
    }
}

/// The Helper's status and jobs; out of reach is a view too, with the reason.
pub fn view(link: &Link) -> HelperView {
    let status = match link.ask(&Request::Status) {
        Ok(Reply::Status(s)) => s,
        Ok(_) => helper::Status::default(),
        Err(error) => {
            // While another request dials, it is being reached, not out of reach.
            let line = if error == t!("helper.connecting") { error.clone() } else { t!("helper.off") };
            return HelperView { on: false, line, error, paused: false, active: 0, progress: None, jobs: vec![], notices: vec![], analysis_waits: String::new() };
        }
    };
    let jobs = link.jobs().unwrap_or_default();
    let progress = jobs.iter().find(|j| j.status == Status::Running).and_then(fraction);
    let line = if status.paused {
        t!("helper.paused")
    } else if status.active > 0 {
        bragd_core::tn!("helper.active", status.active)
    } else {
        t!("helper.idle")
    };
    HelperView {
        on: true,
        error: String::new(),
        line,
        paused: status.paused,
        active: status.active,
        progress,
        jobs: jobs.iter().rev().map(job_view).collect(),
        notices: status.disk.iter().map(disk::Crossed::text).collect(),
        analysis_waits: if status.analysis_waits { t!("jobs.analysis_waits") } else { String::new() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bragd_library::library::Pruned;
    use bragd_library::strip::Rewritten;

    /// A Helper program that is not there is named, with what to do, not as "os error 2".
    #[test]
    fn a_missing_helper_is_named_with_what_to_do() {
        let gone = std::path::Path::new("/nowhere/bragd-helper");
        let e = io::Error::from(io::ErrorKind::NotFound);
        let text = unreachable(Some(gone), &e);
        assert!(text.contains("/nowhere/bragd-helper") && text.contains("Reinstall"), "{text}");
        assert!(!text.contains("os error"), "{text}");
        let here = std::env::current_exe().unwrap();
        assert_eq!(unreachable(Some(&here), &e), t!("helper.unreachable", "why" => e));
    }

    /// Issue 490: while one request dials a Helper that is starting, the others do not wait
    /// behind it; they hear it is being reached, and only one dial is made.
    #[test]
    fn a_dial_does_not_hold_up_other_requests() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, mpsc};
        let link = Arc::new(Link::default());
        let dials = Arc::new(AtomicUsize::new(0));
        let (entered, dialling) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let first = {
            let (link, dials) = (link.clone(), dials.clone());
            std::thread::spawn(move || {
                link.ask_by(&Request::Status, Duration::ZERO, || {
                    dials.fetch_add(1, Ordering::SeqCst);
                    entered.send(()).unwrap();
                    let _ = released.recv();
                    Err("no Helper answered".into())
                })
            })
        };
        dialling.recv().unwrap();
        // Asked from another thread with a guard against a hang: the old code waited here.
        let (said, heard) = mpsc::channel();
        let second = link.clone();
        std::thread::spawn(move || {
            let _ = said.send(second.ask_by(&Request::Status, Duration::ZERO, || unreachable!("a second dial")));
        });
        let answer = heard.recv_timeout(std::time::Duration::from_secs(20)).expect("the second request waited for the dial");
        assert_eq!(answer.unwrap_err(), t!("helper.connecting"));
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap().unwrap_err(), "no Helper answered");
        assert_eq!(dials.load(Ordering::SeqCst), 1);
    }

    /// Issue 586: a request asked during a dial (a translation poll while the Helper restarts)
    /// waits for that dial, up to a limit, and hears how it ended, not "Reaching the Helper…".
    #[test]
    fn a_request_during_a_dial_waits_for_it() {
        use std::sync::{Arc, mpsc};
        let link = Arc::new(Link::default());
        let (entered, dialling) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let first = {
            let link = link.clone();
            std::thread::spawn(move || {
                link.ask_by(&Request::Status, WAIT, || {
                    entered.send(()).unwrap();
                    let _ = released.recv();
                    Err("no Helper answered".into())
                })
            })
        };
        dialling.recv().unwrap();
        let (asking, asked) = mpsc::channel();
        let (said, heard) = mpsc::channel();
        let second = link.clone();
        std::thread::spawn(move || {
            asking.send(()).unwrap();
            // The limit only guards against a hang.
            let _ = said.send(second.ask_by(&Request::Status, Duration::from_secs(60), || unreachable!("a second dial")));
        });
        asked.recv().unwrap();
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap().unwrap_err(), "no Helper answered");
        let answer = heard.recv_timeout(Duration::from_secs(20)).expect("the second request never answered");
        assert_eq!(answer.unwrap_err(), "no Helper answered");
    }

    #[test]
    fn a_strip_report_says_what_goes() {
        let r = Report {
            files: vec![Rewritten { kept: 3, stripped: 7, bytes_before: 10_000, bytes_after: 3_000, ..Default::default() }],
            removed: vec![],
            library: Some(Pruned { games: 7, of: 10, bytes: 2_000_000, ..Default::default() }),
            ..Default::default()
        };
        let text = report(&r);
        assert!(text.contains('7') && text.contains("10") && text.contains("2 MB") && text.contains("3 kB"), "{text}");
        assert_eq!(report(&Report::default()), t!("job.report_nothing"));
    }

    #[test]
    fn a_job_shows_its_progress() {
        let j = Job { id: 1, work: Work::Fetch { source: "twic".into() }, status: Status::Running, done: 25, total: Some(100), error: None, resumed: 0, report: None, lent: None, from: None };
        let v = job_view(&j);
        assert_eq!(v.progress, Some(0.25));
        assert!(v.live && v.what.contains("twic"));
        assert!(!job_view(&Job { status: Status::Done, ..j }).live);
    }

    /// An import that did not read its whole file is not plainly done: how many Games came, how
    /// many did not, and why, for each way to come short.
    #[test]
    fn an_import_that_came_short_says_so() {
        let j = |s: Short| Job {
            id: 1,
            work: Work::Import { path: "/a/t.si4".into(), library: "/l/main.bragd".into(), source: "file".into() },
            status: Status::Done,
            done: 13,
            total: None,
            error: None,
            resumed: 0,
            report: Some(Report { short: vec![s], ..Default::default() }),
            lent: None,
            from: None,
        };
        let s = Short { file: "t.si4".into(), read: 13, ..Default::default() };
        let unknown = "How many more Games it holds is not known.";
        for (s, want) in [
            (Short { missing: 17, ..s.clone() }, "The file is cut short. Games missing at its end: 17.".to_string()),
            (Short { unread: 4, ..s.clone() }, "Games that could not be read: 4.".to_string()),
            (Short { capped: true, ..s.clone() }, format!("{} {unknown}", t!("db.capped", "games" => 13))),
            (Short { error: Some("bad block".into()), ..s.clone() }, format!("{}. {unknown}", t!("db.read_error", "why" => "bad block"))),
        ] {
            let v = job_view(&j(s));
            assert_eq!((v.short, v.report), (true, format!("Games read from t.si4: 13. {want}")));
            assert_ne!(v.status_text, t!("job.status.done"));
        }
        let whole = job_view(&Job { report: None, ..j(s.clone()) });
        assert!(!whole.short && whole.report.is_empty() && whole.status_text == t!("job.status.done"));
        // A fetch also says whether the rest is asked for again.
        let fetch = |again| job_view(&Job { work: Work::Fetch { source: "twic".into() }, report: Some(Report { short: vec![s.clone()], again, ..Default::default() }), ..j(s.clone()) }).report;
        assert!(fetch(true).ends_with(&t!("source.short_again")) && fetch(false).ends_with(&t!("source.short_over")));
    }

    #[test]
    fn background_analysis_says_the_time_left() {
        use bragd_positions::queue::{Job as Analyse, Per};
        let job = Analyse::new("chess", "chess", "stockfish", None, Per::Depth(20), vec![], false, "Grünfeld");
        let j = Job { id: 2, work: Work::Analyse { job }, status: Status::Running, done: 10, total: Some(40), error: None, resumed: 0, report: Some(Report { left: Some(7_300), ..Default::default() }), lent: None, from: None };
        let v = job_view(&j);
        assert!(v.analysis && v.what.contains("Grünfeld") && v.what.contains("Stockfish"), "{}", v.what);
        assert_eq!(v.report, left(7_300));
        assert_ne!(left(7_300), left(61));
        assert_eq!(left(1), left(59), "under a minute is a minute");
        assert!(job_view(&Job { status: Status::Done, ..j }).report.is_empty());
    }
}
