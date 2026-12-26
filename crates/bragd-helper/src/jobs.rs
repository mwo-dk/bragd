//! The Helper's jobs: importing a Foreign database into a Library, merging Duplicates again,
//! exporting a Library to Parquet, fetching a Source, and applying Strip rules to downloads and
//! Libraries. Between jobs, and once an hour, Disk watch checks the limits (`check_disk`). They run one at a time, in the order
//! asked, and pause while the machine runs on its battery. Every job is kept in `state.json`
//! in the Helper's folder, with the Sources' options and what was remembered of each: a job
//! that was running when the Helper stopped (a crash, a logout, a newer Helper taking over)
//! runs again from the start when the next Helper starts. That is safe because an import is
//! idempotent: a Game already in the Library from the same file merges into itself.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use bragd_core::config::Config;
use bragd_library::library::{Error, Library, Progress, Pruned, local_fault};
use bragd_library::slice::FREQUENT_GAMES;
use bragd_library::strip::{self, Rewritten, StripRule};
use serde::{Deserialize, Serialize};

use crate::disk::{self, Crossed};
use crate::net::Fetcher;
use crate::sources::{self, About, AfterImport, Cx, Memo, Options, Short};

/// What a job does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Work {
    /// Every Game of the Foreign database at `path` into `library`, as coming from `source`.
    Import { path: PathBuf, library: PathBuf, source: String },
    /// Headers of the Games with several Sources merged again, by the Source priority.
    Dedupe { library: PathBuf },
    Export { library: PathBuf, to: PathBuf },
    /// What is new at a Source, into the Library of each of its Routes.
    Fetch { source: String },
    /// One Game from a Source's site, by its address or id, into the Library of each Route.
    FetchGame { source: String, game: String },
    /// A Source's Routes' Strip rules applied to its downloads (`AfterImport`: written again
    /// with only the Games some Route keeps, or deleted) and to the Games it brought to each
    /// Route's Library. `dry_run`: nothing changes; the job's report says what would go.
    Strip { source: String, dry_run: bool },
    /// The Strip rule of every Route to a Library applied to its Games (`Library::prune`).
    Prune { library: PathBuf, dry_run: bool },
    /// An engine match (`crate::matches`), its Games into `Setup::library`. Matches run beside
    /// the other jobs, one at a time, so a long one never holds up a Source.
    Match { setup: bragd_engines::matches::Setup },
    /// Positions for the Position store (`crate::analysis`), on a worker of their own inside the
    /// limits of `[analysis]`; a job from a Game the user opened (`Job::low`) after the others.
    Analyse { job: bragd_positions::queue::Job },
    /// A Comment's `text` into `language` (a locale code) by the language model, on a worker
    /// of its own. Queued when this machine has no model ready, for a Peer whose model is, and
    /// kept in this machine's translations.
    Translate { text: String, language: String },
    /// Commentary on a move (`mv`, empty for the position) in `language`, written by the
    /// language model from `facts`, which the asking machine gathered from its Position store:
    /// a Peer needs nothing else. Kept in this machine's Position store, which its Peers sync.
    Commentary { family: String, variant: String, key: u64, mv: String, language: String, facts: String },
    /// *Write Commentary* for a Slice: the facts of each judged move of its Games of `family`
    /// (empty: any) with no Commentary in `language` yet (`commentary::slice`), each queued as a
    /// `Commentary` job. Only when the user asks, after being told how many.
    SliceCommentary { library: PathBuf, slice: String, family: String, language: String },
    /// *Analyse in background* for a Slice: the `top` positions its Games of `family` (empty:
    /// any) reach most often (`Library::frequent`), counted here with progress and Stop, then
    /// one `Analyse` job per Variant and Engine of `engines` that plays it, each to `per`.
    SliceAnalyse { library: PathBuf, slice: String, family: String, engines: Vec<crate::analysis::Chosen>, per: bragd_positions::queue::Per, top: u32 },
    /// The solved table of an Ur Variant's rule set (`bragd_engines::ur_table`), worked out on
    /// every core; on the matches' worker, as it runs for minutes.
    UrTable { variant: String },
}

/// The workers that take jobs: one for most, one for engine matches and Ur's solved tables,
/// one for background analysis and one for the language model, so a long match, table or
/// analysis never holds up a Source or a translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    Main,
    Matches,
    Analysis,
    Model,
}

impl Lane {
    pub fn of(work: &Work) -> Lane {
        match work {
            Work::Match { .. } | Work::UrTable { .. } => Lane::Matches,
            Work::Analyse { .. } => Lane::Analysis,
            Work::Translate { .. } | Work::Commentary { .. } => Lane::Model,
            _ => Lane::Main,
        }
    }
}

/// Jobs from Games the user opened, queued at most: the oldest give way.
const LOW_QUEUED: usize = 20;

/// What a Strip or Prune job did, or would do in a dry run, how far a match is, and what an
/// import or a fetch could not read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Downloads written again with only the Games kept.
    pub files: Vec<Rewritten>,
    /// Downloads deleted, with their sizes.
    pub removed: Vec<(PathBuf, u64)>,
    /// What went from the Libraries, added up.
    pub library: Option<Pruned>,
    /// A match's results so far, one character per Game of its schedule
    /// (`bragd_engines::matches::unplayed`).
    #[serde(default)]
    pub results: Option<String>,
    /// Background analysis: an estimate of the seconds left.
    #[serde(default)]
    pub left: Option<u64>,
    /// A translation or a Commentary, once done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<bragd_model::Translation>,
    /// The files of an import or a fetch whose Games did not all come in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub short: Vec<Short>,
    /// *Analyse in background*'s count (`Work::SliceAnalyse`): the analysis jobs it queued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<u64>,
    /// The Source's next fetch asks for the `short` files again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    pub work: Work,
    pub status: Status,
    /// How far: Games read, Games merged, rows written, or bytes downloaded.
    pub done: u64,
    /// Out of how many, when that is known.
    pub total: Option<u64>,
    pub error: Option<String>,
    /// How often it was started again after the Helper stopped while it ran.
    #[serde(default)]
    pub resumed: u32,
    /// What a Strip or Prune job did, once it is done.
    #[serde(default)]
    pub report: Option<Report>,
    /// Lent to a Peer (the shared queue): it runs there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lent: Option<Lease>,
    /// Borrowed from a Peer: it runs here for that Peer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Owner>,
}

/// A job lent to a Peer, until `until` (seconds since 1970) unless the Peer renews it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    /// The Peer's id and name.
    pub peer: String,
    pub name: String,
    pub until: u64,
}

/// The Peer a borrowed job belongs to, and the job's id there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub peer: String,
    pub name: String,
    pub id: u64,
}

/// How a job lent to a Peer came back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// Done there: the positions done; the results come with the Position store's sync.
    Done { done: u64 },
    /// A model job done there: a translation, or a Commentary's text. The owner keeps it.
    Translated { translation: bragd_model::Translation },
    /// That Peer cannot do it (no such Engine, too old an Edition, it failed there): it goes
    /// back to the queue, and is not lent to that Peer again.
    Cannot { why: String },
    /// That Peer stopped (it was told to, or its Helper left): back to the queue.
    Stopped,
}

/// The Helper's side of the shared queue (`crate::share`): asks Peers for work, and tells
/// them how it goes.
pub trait Peers: Send + Sync {
    /// A job from a Peer for `lane`, now that this machine has nothing of its own there.
    fn borrow(&self, lane: Lane) -> Option<(Owner, Work)>;
    /// Tells the owner how far: false when it wants the job back (cancelled, or the lease lost).
    fn renew(&self, owner: &Owner, done: u64, total: Option<u64>) -> bool;
    fn give_back(&self, owner: &Owner, outcome: Outcome);
}

/// How long a Peer keeps a job lent without renewing it.
pub const LEASE: u64 = 600;
/// The most a job lent to a Peer may take as JSON: what a reply carries, less room for its
/// envelope.
const LEND_MAX: u64 = bragd_peers::REPLY_MAX - 64 * 1024;
/// How often a Peer working on a job renews it.
const RENEW: Duration = Duration::from_secs(60);

/// What is kept of a Source: the user's options (none until changed) and what the fetches
/// remembered.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceState {
    pub options: Option<Options>,
    pub memo: Memo,
}

/// `state.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub next_id: u64,
    pub jobs: Vec<Job>,
    pub sources: BTreeMap<String, SourceState>,
}

/// Finished jobs kept for the list.
const KEEP: usize = 100;

/// `state.json`'s format: its `format` key.
pub const FORMAT: bragd_core::format::Json = bragd_core::format::Json { file: "helper/state.json", migrations: &[] };

impl State {
    /// Missing: empty. Unreadable or broken: moved aside to `state.json.bad` (or
    /// `state.json.<time>.bad` when that is taken) and started empty, so a broken file never
    /// stops the Helper, and saving never writes over it. From a newer Bragd: started empty
    /// and never saved over (false).
    pub fn load(path: &Path) -> (State, bool) {
        let read = std::fs::read(path).map_err(|e| e.to_string());
        if read.as_ref().is_err_and(|_| !path.exists()) {
            return (State::default(), true);
        }
        let mut v = match read.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return (State::set_aside(path, &e), true),
        };
        if let Err(e) = FORMAT.upgrade(&mut v) {
            crate::note(format_args!("{}: {e}", path.display()));
            return (State::default(), false);
        }
        match serde_json::from_value(v) {
            Ok(st) => (st, true),
            Err(e) => (State::set_aside(path, &e.to_string()), true),
        }
    }

    fn set_aside(path: &Path, why: &str) -> State {
        let mut bad = path.with_extension("json.bad");
        if bad.exists() {
            bad = path.with_extension(format!("json.{}.bad", bragd_core::fs::now()));
        }
        crate::note(format_args!("{} could not be read ({why}): set aside as {}", path.display(), bad.display()));
        let _ = std::fs::rename(path, bad);
        State::default()
    }

    /// As `state.json` holds it.
    pub fn to_json(&self) -> Vec<u8> {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        FORMAT.stamp(&mut v);
        serde_json::to_vec_pretty(&v).unwrap_or_default()
    }
}

/// `knowledge.max_unpack_ratio`, read at each job so a change in Settings needs no restart.
fn max_ratio() -> u64 {
    Config::load().unwrap_or_default().knowledge.max_unpack_ratio
}

/// A Source's id as a folder name of its own: letters, digits and `-` stay, and every other
/// byte is written `_` and its two hex digits, so no two ids share a folder (`custom:club.a` is
/// `custom_3aclub_2ea`, `custom:club_a` is `custom_3aclub_5fa`).
fn folder_name(id: &str) -> String {
    id.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' { (b as char).to_string() } else { format!("_{b:02x}") }).collect()
}

/// The jobs and the Sources, shared by the connections and the worker.
pub struct Jobs {
    dir: PathBuf,
    /// Bragd's data folder: the Position store and the translations.
    data: PathBuf,
    /// False when `state.json` is from a newer Bragd: it is left as it is.
    keep: bool,
    state: Mutex<State>,
    wake: Condvar,
    net: Box<dyn Fetcher>,
    library: PathBuf,
    priority: Vec<String>,
    battery: Box<dyn Fn() -> bool + Send + Sync>,
    /// The engine images Bragd pulled, with their sizes (`disk::pulled_images`).
    images: Box<dyn Fn() -> Vec<(String, u64)> + Send + Sync>,
    /// The limits crossed at the last check.
    crossed: Mutex<Vec<Crossed>>,
    /// Work waits for the machine to be plugged in.
    pub paused: AtomicBool,
    /// Background analysis waits for its hours, or for the machine to be plugged in.
    pub analysis_waits: AtomicBool,
    quit: AtomicBool,
    cancelled: Mutex<HashSet<u64>>,
    /// Jobs a Peer could not do, by id and Peer: not lent to it again.
    declined: Mutex<HashSet<(u64, String)>>,
    /// The shared queue, once Peers are on.
    pub peers: OnceLock<Arc<dyn Peers>>,
    /// The windows whose rated online Game against a person is on.
    pub fairplay: crate::fairplay::Board,
    /// How many times `state.json` was written.
    #[cfg(test)]
    saves: std::sync::atomic::AtomicUsize,
}

impl Jobs {
    /// The jobs kept in `dir`, the ones that were running queued again. Sources go into
    /// `library`, merged by `priority`. `images`: the engine images Bragd pulled, for Disk watch.
    /// `data`: Bragd's data folder, where the Position store and the translations are.
    #[allow(clippy::too_many_arguments, reason = "one argument per part, each named where it is called")]
    pub fn open(dir: &Path, data: &Path, net: Box<dyn Fetcher>, library: PathBuf, priority: Vec<String>, battery: Box<dyn Fn() -> bool + Send + Sync>, images: Box<dyn Fn() -> Vec<(String, u64)> + Send + Sync>) -> Arc<Jobs> {
        let (mut state, keep) = State::load(&dir.join("state.json"));
        for j in state.jobs.iter_mut().filter(|j| matches!(j.status, Status::Queued | Status::Running)) {
            if j.from.is_some() {
                // Its owner lends it again once the lease runs out.
                j.status = Status::Cancelled;
            } else if j.status == Status::Running {
                crate::note(format_args!("job {} was stopped while it ran: it starts again", j.id));
                j.status = Status::Queued;
                j.resumed += 1;
            }
            j.lent = None;
        }
        let jobs = Arc::new(Jobs {
            dir: dir.to_path_buf(),
            data: data.to_path_buf(),
            keep,
            state: Mutex::new(state),
            wake: Condvar::new(),
            net,
            library,
            priority,
            battery,
            images,
            crossed: Mutex::default(),
            paused: AtomicBool::new(false),
            analysis_waits: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            cancelled: Mutex::default(),
            declined: Mutex::default(),
            peers: OnceLock::new(),
            fairplay: Default::default(),
            #[cfg(test)]
            saves: Default::default(),
        });
        jobs.save(&jobs.lock());
        jobs
    }

    /// Bragd's data folder, where the Position store and the translations are.
    pub fn data(&self) -> &Path {
        &self.data
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, st: &State) {
        if !self.keep {
            return;
        }
        #[cfg(test)]
        self.saves.fetch_add(1, Ordering::Relaxed);
        let text = st.to_json();
        if let Err(e) = bragd_core::fs::replace(&self.dir.join("state.json"), &text, true) {
            crate::note(format_args!("state.json could not be saved: {e}"));
        }
    }

    /// Queues `work`: its id.
    pub fn add(&self, work: Work) -> u64 {
        self.add_from(work, None)
    }

    /// Queues every one of `works`, in order, under one lock and with one save: their ids.
    pub fn add_all(&self, works: Vec<Work>) -> Vec<u64> {
        self.add_all_from(works, None)
    }

    /// Queues `work`, borrowed from a Peer when `from` says so: its id here.
    fn add_from(&self, work: Work, from: Option<Owner>) -> u64 {
        self.add_all_from(vec![work], from)[0]
    }

    fn add_all_from(&self, works: Vec<Work>, from: Option<Owner>) -> Vec<u64> {
        let mut st = self.lock();
        let ids = works.into_iter().map(|work| Self::push(&mut st, work, from.clone())).collect();
        // The oldest finished ones go.
        let finished = st.jobs.iter().filter(|j| !matches!(j.status, Status::Queued | Status::Running)).count();
        let mut extra = finished.saturating_sub(KEEP);
        st.jobs.retain(|j| {
            let go = extra > 0 && !matches!(j.status, Status::Queued | Status::Running);
            extra -= usize::from(go);
            !go
        });
        self.save(&st);
        self.wake.notify_all();
        ids
    }

    /// Puts `work` in the queue of `st`, unsaved: its id.
    fn push(st: &mut State, work: Work, from: Option<Owner>) -> u64 {
        if let Work::Analyse { job } = &work
            && job.low
        {
            // A Game opened again is not queued twice; the oldest of too many give way.
            if let Some(j) = st.jobs.iter().find(|j| j.work == work && matches!(j.status, Status::Queued | Status::Running)) {
                return j.id;
            }
            let low: Vec<u64> = st.jobs.iter().filter(|j| j.status == Status::Queued && matches!(&j.work, Work::Analyse { job } if job.low)).map(|j| j.id).collect();
            for id in low.iter().take((low.len() + 1).saturating_sub(LOW_QUEUED)) {
                if let Some(j) = st.jobs.iter_mut().find(|j| j.id == *id) {
                    j.status = Status::Cancelled;
                }
            }
        }
        st.next_id += 1;
        let id = st.next_id;
        st.jobs.push(Job { id, work, status: Status::Queued, done: 0, total: None, error: None, resumed: 0, report: None, lent: None, from });
        id
    }

    /// Cancels job `id`: a queued one at once, a running one at its next stop. False when there
    /// is no such job still to finish.
    pub fn cancel(&self, id: u64) -> bool {
        let mut st = self.lock();
        let Some(j) = st.jobs.iter_mut().find(|j| j.id == id) else { return false };
        match j.status {
            Status::Queued => j.status = Status::Cancelled,
            // A lent one: its Peer hears so when it next renews, and gives it back.
            Status::Running => {
                self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
            }
            _ => return false,
        }
        self.save(&st);
        true
    }

    pub fn list(&self) -> Vec<Job> {
        self.lock().jobs.clone()
    }

    /// How many jobs are queued or running.
    pub fn active(&self) -> usize {
        self.lock().jobs.iter().filter(|j| matches!(j.status, Status::Queued | Status::Running)).count()
    }

    /// Whether a job runs now and is not waiting (for the mains, or background analysis for its
    /// hours): the Helper does not leave in the middle.
    pub fn busy(&self) -> bool {
        let waits = |j: &Job| if Lane::of(&j.work) == Lane::Analysis { self.analysis_waits.load(Ordering::Relaxed) } else { self.paused.load(Ordering::Relaxed) };
        self.lock().jobs.iter().any(|j| j.status == Status::Running && !waits(j))
    }

    /// Every Source, built in or a custom URL, with its options and what was remembered.
    pub fn sources(&self) -> Vec<(About, Options, Memo)> {
        let st = self.lock();
        let custom = st.sources.iter().filter(|(id, _)| id.starts_with(sources::CUSTOM));
        let all = sources::builtin().into_iter().chain(custom.map(|(id, s)| sources::find(id, &s.options.clone().map(|o| o.url).unwrap_or_default()).expect("a custom URL Source")));
        all.map(|s| {
            let a = s.about();
            let kept = st.sources.get(&a.id).cloned().unwrap_or_default();
            let o = kept.options.unwrap_or_else(|| a.defaults());
            (a, o, kept.memo)
        })
        .collect()
    }

    /// Sets a Source's options, its Routes among them. A custom URL one is made by naming it
    /// `custom:<name>`, with a URL.
    pub fn set_source(&self, id: &str, options: Options) -> Result<(), String> {
        if id.starts_with(sources::CUSTOM) && !(options.url.starts_with("https://") || options.url.starts_with("http://")) {
            return Err(format!("{id}: a custom URL Source needs an http(s) address"));
        }
        if options.routes.is_empty() {
            return Err(format!("{id}: a Source needs a Route"));
        }
        let mut libraries = HashSet::new();
        for r in &options.routes {
            if !sources::library_name(&r.library) {
                return Err(format!("{id}: {:?} cannot name a Library", r.library));
            }
            if !libraries.insert(r.library.as_str()) {
                return Err(format!("{id}: two Routes go to the Library {}", r.library));
            }
        }
        if sources::find(id, &options.url).is_none() {
            return Err(format!("no Source {id}"));
        }
        let mut st = self.lock();
        st.sources.entry(id.into()).or_default().options = Some(options);
        self.save(&st);
        self.wake.notify_all();
        Ok(())
    }

    /// Removes a custom URL Source: its options, what its fetches remembered, and its
    /// downloads. The Games it brought stay in the Libraries. A built-in Source cannot be
    /// removed (it is turned off), nor a Source with a job queued or running.
    pub fn remove_source(&self, id: &str) -> Result<(), String> {
        if !id.starts_with(sources::CUSTOM) {
            return Err(format!("{id}: only a custom URL Source can be removed"));
        }
        let mut st = self.lock();
        let busy = st.jobs.iter().any(|j| matches!(j.status, Status::Queued | Status::Running) && matches!(&j.work, Work::Fetch { source } | Work::Strip { source, .. } if source == id));
        if busy {
            return Err(format!("{id}: a job of this Source is under way"));
        }
        if st.sources.remove(id).is_none() {
            return Err(format!("no Source {id}"));
        }
        self.save(&st);
        drop(st);
        let dir = self.source_dir(id);
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", dir.display())),
            _ => Ok(()),
        }
    }

    /// The user's yes to a download over a Source's cap: its next fetch may download what the
    /// server said, once, and is queued now. The job's id.
    pub fn allow_download(&self, id: &str) -> Result<u64, String> {
        {
            let mut st = self.lock();
            let memo = &mut st.sources.get_mut(id).ok_or_else(|| format!("no Source {id}"))?.memo;
            let size = memo.too_big.take().ok_or_else(|| format!("{id} has no download waiting for a yes"))?;
            memo.allowed = Some(size);
            self.save(&st);
        }
        Ok(self.add(Work::Fetch { source: id.into() }))
    }

    /// Queues a fetch of every Source due at `now` that may go on a connection `metered` and
    /// is not queued already: the ids of the jobs.
    pub fn queue_due(&self, now: u64, metered: Option<bool>) -> Vec<u64> {
        // Offline nothing is due: a fetch could only fail.
        if self.net.offline() {
            return vec![];
        }
        let sources = self.sources();
        let due: Vec<String> = {
            let st = self.lock();
            let queued = |id: &str| st.jobs.iter().any(|j| matches!(&j.work, Work::Fetch { source } if source == id) && matches!(j.status, Status::Queued | Status::Running));
            sources
                .into_iter()
                .filter(|(a, o, m)| a.fetchable && !m.paused && sources::due(o, m, now) && sources::may_fetch(o, metered) && !queued(&a.id))
                .map(|(a, _, _)| a.id)
                .collect()
        };
        due.into_iter().map(|source| self.add(Work::Fetch { source })).collect()
    }

    /// Asked between pieces of work: true to stop (cancelled, or the Helper leaves). Waits here
    /// while the machine runs on its battery.
    fn should_stop(&self, id: u64) -> bool {
        loop {
            if self.quit.load(Ordering::Relaxed) || self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).contains(&id) {
                return true;
            }
            if !(self.battery)() {
                self.paused.store(false, Ordering::Relaxed);
                return false;
            }
            self.paused.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(if cfg!(test) { 10 } else { 1000 }));
        }
    }

    fn progress(&self, id: u64, done: u64, total: Option<u64>) {
        if let Some(j) = self.lock().jobs.iter_mut().find(|j| j.id == id) {
            j.done = done;
            j.total = total;
        }
    }

    fn open_library(&self, path: &Path) -> Result<Library, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut lib = Library::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        lib.set_priority(&self.priority.iter().map(String::as_str).collect::<Vec<_>>());
        lib.max_ratio = max_ratio();
        Ok(lib)
    }

    fn import(&self, id: u64, lib: &mut Library, path: &Path, source: &str) -> Result<u64, String> {
        let stop = || self.should_stop(id);
        let p = lib.import(path, source, &stop, &mut |p| self.progress(id, p.read as u64, None)).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(s) = Short::of(path, &p) {
            self.set_report(id, Report { short: vec![s], ..Default::default() });
        }
        Ok(p.read as u64)
    }

    /// Runs the first queued job other than a match: false when there is none.
    pub fn run_next(&self) -> bool {
        self.run_first(Lane::Main)
    }

    /// The first queued job of `lane` (for analysis, the ones asked for before those from Games
    /// opened): its place in the list.
    fn first_queued(st: &State, lane: Lane) -> Option<usize> {
        let queued = |low: bool| st.jobs.iter().position(|j| j.status == Status::Queued && Lane::of(&j.work) == lane && matches!(&j.work, Work::Analyse { job } if job.low) == low);
        queued(false).or_else(|| queued(true))
    }

    /// Runs the first queued job of `lane`: false when there is none.
    pub fn run_first(&self, lane: Lane) -> bool {
        let (id, work, from) = {
            let mut st = self.lock();
            let Some(i) = Self::first_queued(&st, lane) else { return false };
            let j = &mut st.jobs[i];
            j.status = Status::Running;
            let next = (j.id, j.work.clone(), j.from.clone());
            self.save(&st);
            next
        };
        let done = self.run(id, &work, from.as_ref());
        let quit = self.quit.load(Ordering::Relaxed);
        let cancelled = self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        if let (Some(owner), Some(peers)) = (&from, self.peers.get()) {
            let report = self.lock().jobs.iter().find(|j| j.id == id).and_then(|j| j.report.clone());
            let outcome = match &done {
                _ if quit || cancelled => Outcome::Stopped,
                Ok(n) => match report.and_then(|r| r.translation) {
                    Some(translation) => Outcome::Translated { translation },
                    None => Outcome::Done { done: *n },
                },
                Err(e) => Outcome::Cannot { why: e.clone() },
            };
            peers.give_back(owner, outcome);
        }
        let mut st = self.lock();
        if let Some(j) = st.jobs.iter_mut().find(|j| j.id == id) {
            match done {
                // Left as running: the next Helper starts it again.
                _ if quit => {}
                _ if cancelled => j.status = Status::Cancelled,
                Ok(n) => {
                    j.status = Status::Done;
                    j.done = n;
                }
                Err(e) => {
                    crate::note(format_args!("job {id} failed: {e}"));
                    j.status = Status::Failed;
                    j.error = Some(e);
                }
            }
        }
        self.save(&st);
        true
    }

    fn run(&self, id: u64, work: &Work, from: Option<&Owner>) -> Result<u64, String> {
        match work {
            Work::Import { path, library, source } => {
                if !path.exists() {
                    return Err(format!("{} is not there any more", path.display()));
                }
                self.import(id, &mut self.open_library(library)?, path, source)
            }
            Work::Dedupe { library } => {
                let stop = || self.should_stop(id);
                let n = self.open_library(library)?.merge_again(&stop, &mut |done, all| self.progress(id, done as u64, Some(all as u64))).map_err(|e| e.to_string())?;
                Ok(n as u64)
            }
            Work::Export { library, to } => bragd_library::export::to_parquet(&self.open_library(library)?, to).map_err(|e| format!("{}: {e}", to.display())),
            Work::Fetch { source } => self.fetch(id, source, None),
            Work::FetchGame { source, game } => self.fetch(id, source, Some(game)),
            Work::Strip { source, dry_run } => self.strip(id, source, *dry_run),
            Work::Prune { library, dry_run } => {
                let stop = || self.should_stop(id);
                let p = self.open_library(library)?.prune(&self.rules_for(library), *dry_run, None, &stop, &mut |n, of| self.progress(id, n, Some(of))).map_err(|e| format!("{}: {e}", library.display()))?;
                let games = p.games;
                self.set_report(id, Report { library: Some(p), ..Default::default() });
                Ok(games)
            }
            Work::Match { setup } => self.play_match(id, setup),
            Work::Analyse { job } => self.analyse(id, job, from),
            Work::Translate { text, language } => {
                let t = bragd_model::ask(&Config::load().unwrap_or_default().model, text, language)?;
                // Borrowed: the owner keeps it, not this machine.
                if from.is_none() {
                    let store = bragd_model::Translations::open(&self.data.join("translations.sqlite")).map_err(|e| e.to_string())?;
                    store.put(text.trim(), language, &t).map_err(|e| e.to_string())?;
                }
                self.set_report(id, Report { translation: Some(t), ..Default::default() });
                Ok(1)
            }
            Work::SliceCommentary { library, slice, family, language } => {
                let cfg = Config::load().unwrap_or_default();
                let store = bragd_positions::Store::open(&self.data.join("positions.sqlite")).map_err(|e| e.to_string())?;
                let stop = || self.should_stop(id);
                let todo = crate::commentary::slice(&cfg, &store, &self.open_library(library)?, slice, family, language, &stop, &mut |n, of| self.progress(id, n, Some(of)))?;
                if self.should_stop(id) {
                    return Ok(0);
                }
                let queued = todo.len() as u64;
                self.add_all(todo.into_iter().map(|f| Work::Commentary { family: f.family, variant: f.variant, key: f.key, mv: f.mv, language: language.clone(), facts: f.text }).collect());
                Ok(queued)
            }
            Work::SliceAnalyse { library, slice, family, engines, per, top } => {
                let lib = self.open_library(library)?;
                let ids = lib.slice_games(slice).map_err(|e| e.to_string())?;
                let stop = || self.should_stop(id);
                let found = lib.frequent(&ids, family, *top as usize, &stop, &mut |n, of| self.progress(id, n, Some(of))).map_err(|e| e.to_string())?;
                if self.should_stop(id) {
                    return Ok(0);
                }
                let jobs = crate::analysis::slice_jobs(&Config::load().unwrap_or_default(), slice, &found, engines, *per);
                let queued = self.add_all(jobs.into_iter().map(|job| Work::Analyse { job }).collect()).len() as u64;
                self.set_report(id, Report { queued: Some(queued), ..Default::default() });
                Ok(ids.len().min(FREQUENT_GAMES) as u64)
            }
            Work::UrTable { variant } => {
                let rules = bragd_games::ur_rules(variant).ok_or_else(|| format!("{variant} is not an Ur Variant"))?;
                let path = bragd_engines::ur_table::path_in(&self.data, rules);
                let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
                let stop = || self.should_stop(id);
                let stats = bragd_engines::ur_table::compute(rules, &path, threads, &stop, &|done, all| self.progress(id, done, Some(all)))?;
                Ok(stats.states)
            }
            Work::Commentary { language, facts, .. } => {
                let t = bragd_model::commentary(&Config::load().unwrap_or_default().model, facts, language)?;
                if from.is_none() {
                    self.keep_commentary(work, &t)?;
                }
                self.set_report(id, Report { translation: Some(t), ..Default::default() });
                Ok(1)
            }
        }
    }

    /// The Commentary a model wrote for `work` (a `Work::Commentary`), into this machine's
    /// Position store.
    fn keep_commentary(&self, work: &Work, t: &bragd_model::Translation) -> Result<(), String> {
        let Work::Commentary { family, variant, key, mv, language, .. } = work else { return Ok(()) };
        let c = bragd_positions::Commentary { family: family.clone(), variant: variant.clone(), key: *key, mv: mv.clone(), language: language.clone(), model: t.model.clone(), text: t.text.clone(), time: t.time };
        let mut store = bragd_positions::Store::open(&self.data.join("positions.sqlite")).map_err(|e| e.to_string())?;
        store.put_commentary(&c).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Background analysis of `job`, its results into the Position store: the positions done.
    fn analyse(&self, id: u64, job: &bragd_positions::queue::Job, from: Option<&Owner>) -> Result<u64, String> {
        let cfg = Config::load().unwrap_or_default();
        let store = self.data.join("positions.sqlite");
        let chosen = bragd_engines::local::resolve(&cfg, &job.engine, &job.variant)?;
        let stop = || self.quit.load(Ordering::Relaxed) || self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).contains(&id);
        let start = || {
            use bragd_engines::Session;
            let (mut e, notation) = bragd_engines::local::start(&cfg, &chosen, &job.variant, &stop)?;
            // One thread each: `[analysis] threads` says how many engines run at once.
            if e.about().option("Threads").is_some() {
                e.set_option("Threads", "1").map_err(|e| e.to_string())?;
            }
            let edition = bragd_engines::edition::of(&job.engine, e.about(), &chosen.program);
            Ok(crate::analysis::Started { session: Box::new(e), notation, edition })
        };
        let gate = || self.analysis_gate(id);
        // The first progress tells the owner at once, then every `RENEW`.
        let renewed: Mutex<Option<std::time::Instant>> = Mutex::new(None);
        let progress = |p: crate::analysis::Progress| {
            if let Some(j) = self.lock().jobs.iter_mut().find(|j| j.id == id) {
                j.done = p.done;
                j.total = Some(p.total);
                j.report.get_or_insert_with(Report::default).left = p.left;
            }
            // A borrowed job tells its owner how far, and stops when the owner wants it back.
            if let (Some(owner), Some(peers)) = (from, self.peers.get()) {
                let mut at = renewed.lock().unwrap_or_else(|e| e.into_inner());
                if at.is_none_or(|t| t.elapsed() >= RENEW) {
                    *at = Some(std::time::Instant::now());
                    if !peers.renew(owner, p.done, Some(p.total)) {
                        self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
                    }
                }
            }
        };
        crate::analysis::run(&crate::analysis::Run { job, store: &store, engines: cfg.analysis.engines(), start: &start, gate: &gate, stop: &stop, progress: &progress })
    }

    /// Whether background analysis may run now, by `[analysis]` as read now: inside its hours,
    /// and plugged in unless allowed on the battery.
    fn analysis_open(&self) -> bool {
        let a = Config::load().unwrap_or_default().analysis;
        (a.on_battery || !(self.battery)()) && a.hour_allowed(crate::analysis::local_hour())
    }

    /// Whether this machine may take a job of `lane` from a Peer now: background analysis
    /// inside its limits, model jobs with a model ready.
    fn can_take(&self, lane: Lane) -> bool {
        match lane {
            Lane::Analysis => self.analysis_open(),
            Lane::Model => bragd_model::ready(&Config::load().unwrap_or_default().model),
            Lane::Main | Lane::Matches => false,
        }
    }

    /// Nothing of its own to do in `lane`: runs a job a Peer has for this machine, if one has.
    /// True when one ran.
    pub fn run_borrowed(&self, lane: Lane) -> bool {
        let Some(peers) = self.peers.get() else { return false };
        if !self.can_take(lane) {
            return false;
        }
        let Some((owner, work)) = peers.borrow(lane) else { return false };
        self.add_from(work, Some(owner));
        self.run_first(lane)
    }

    /// The first job of `lane` queued here that the Peer `peer` may take, lent to it for
    /// `LEASE`; for analysis, the ones asked for before those from Games opened, and among
    /// those the ones whose Engine it runs from its image (`containers`): the same Edition on
    /// every machine. Never a job borrowed from another Peer, nor one that Peer could not do.
    pub fn lend(&self, peer: &str, name: &str, lane: Lane, containers: &[String], now: u64) -> Option<(u64, Work)> {
        if !matches!(lane, Lane::Analysis | Lane::Model) {
            return None;
        }
        self.expire(now);
        let declined = self.declined.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut st = self.lock();
        // A job its reply could not carry stays here, for this machine's own worker.
        let fits = |j: &Job| serde_json::to_vec(&j.work).is_ok_and(|v| (v.len() as u64) < LEND_MAX);
        let ok = |j: &Job| j.status == Status::Queued && j.from.is_none() && Lane::of(&j.work) == lane && !declined.contains(&(j.id, peer.to_string())) && fits(j);
        let rank = |j: &Job| match &j.work {
            Work::Analyse { job } => (job.low, !containers.contains(&job.engine)),
            _ => (false, false),
        };
        // The first of the best: `min_by_key` keeps the earliest of equals.
        let i = st.jobs.iter().enumerate().filter(|(_, j)| ok(j)).min_by_key(|(_, j)| rank(j))?.0;
        let j = &mut st.jobs[i];
        j.status = Status::Running;
        j.lent = Some(Lease { peer: peer.into(), name: name.into(), until: now + LEASE });
        if let Work::Analyse { job } = &j.work {
            (j.done, j.total) = (0, Some(job.spots.len() as u64));
        }
        let lent = (j.id, j.work.clone());
        self.save(&st);
        Some(lent)
    }

    /// The job `id` lent to `peer`, renewed with how far it is: false when it is not lent to
    /// that Peer any more, or was cancelled here.
    pub fn renew(&self, peer: &str, id: u64, done: u64, total: Option<u64>, now: u64) -> bool {
        if self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).contains(&id) {
            return false;
        }
        let mut st = self.lock();
        let Some(j) = st.jobs.iter_mut().find(|j| j.id == id && j.status == Status::Running && j.lent.as_ref().is_some_and(|l| l.peer == peer)) else { return false };
        (j.done, j.total) = (done, total);
        if let Some(l) = j.lent.as_mut() {
            l.until = now + LEASE;
        }
        true
    }

    /// The job `id` that `peer` had, back with how it went: false when it was not lent to `peer`.
    pub fn returned(&self, peer: &str, id: u64, outcome: Outcome) -> bool {
        let cancelled = self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        let mut st = self.lock();
        let Some(j) = st.jobs.iter_mut().find(|j| j.id == id && j.lent.as_ref().is_some_and(|l| l.peer == peer)) else { return false };
        let name = j.lent.take().map(|l| l.name).unwrap_or_default();
        j.status = Status::Queued;
        match outcome {
            _ if cancelled => j.status = Status::Cancelled,
            Outcome::Done { done } => (j.status, j.done) = (Status::Done, done),
            Outcome::Translated { translation } => {
                let kept = match &j.work {
                    Work::Translate { text, language } => Some(bragd_model::Translations::open(&self.data.join("translations.sqlite")).map_err(|e| e.to_string()).and_then(|s| s.put(text.trim(), language, &translation).map_err(|e| e.to_string()))),
                    w @ Work::Commentary { .. } => Some(self.keep_commentary(w, &translation)),
                    _ => None,
                };
                match kept {
                    Some(Ok(())) => {
                        j.status = Status::Done;
                        j.report.get_or_insert_with(Report::default).translation = Some(translation);
                    }
                    Some(Err(e)) => (j.status, j.error) = (Status::Failed, Some(e)),
                    None => {}
                }
            }
            Outcome::Cannot { why } => {
                crate::note(format_args!("job {id}: {name} cannot do it: {why}"));
                self.declined.lock().unwrap_or_else(|e| e.into_inner()).insert((id, peer.into()));
            }
            Outcome::Stopped => {}
        }
        self.save(&st);
        self.wake.notify_all();
        true
    }

    /// Jobs whose lease ran out by `now` go back to the queue: their Peer went away.
    pub fn expire(&self, now: u64) {
        let mut st = self.lock();
        let mut changed = false;
        for j in st.jobs.iter_mut().filter(|j| j.status == Status::Running && j.lent.as_ref().is_some_and(|l| l.until < now)) {
            crate::note(format_args!("job {}: {} did not renew it: back in the queue", j.id, j.lent.as_ref().map_or("", |l| l.name.as_str())));
            (j.status, j.lent) = (Status::Queued, None);
            changed = true;
        }
        if changed {
            self.save(&st);
            self.wake.notify_all();
        }
    }

    /// Asked before each position of background analysis: waits while `[analysis]` holds it back
    /// (outside its hours, or on the battery unless allowed), as read now, so a change in
    /// Settings counts at once. True to stop.
    fn analysis_gate(&self, id: u64) -> bool {
        loop {
            if self.quit.load(Ordering::Relaxed) || self.cancelled.lock().unwrap_or_else(|e| e.into_inner()).contains(&id) {
                return true;
            }
            let go = self.analysis_open();
            self.analysis_waits.store(!go, Ordering::Relaxed);
            if go {
                return false;
            }
            std::thread::sleep(Duration::from_millis(if cfg!(test) { 10 } else { 1000 }));
        }
    }

    /// Plays the match on from the results kept in its report, each Game into its Library as it
    /// ends: the Games played.
    fn play_match(&self, id: u64, setup: &bragd_engines::matches::Setup) -> Result<u64, String> {
        let kept = self.lock().jobs.iter().find(|j| j.id == id).and_then(|j| j.report.as_ref()?.results.clone()).unwrap_or_default();
        let lib = Mutex::new(self.open_library(&setup.library)?);
        let total = bragd_engines::matches::schedule(&setup.kind, setup.engines.len(), setup.rounds).len() as u64;
        let played = |r: &str| r.chars().filter(|c| *c != '.').count() as u64;
        self.progress(id, played(&kept), Some(total));
        let stop = || self.should_stop(id);
        let done = |i: usize, game: bragd_library::library::NewGame, results: &str| {
            // Not stored, not counted: the results are kept only for Games in the Library.
            lib.lock().unwrap_or_else(|e| e.into_inner()).add(&game, crate::matches::SOURCE, &format!("{id}:{i}")).map_err(|e| format!("Game {} could not be kept in {}: {e}", i + 1, setup.library.display()))?;
            let mut st = self.lock();
            if let Some(j) = st.jobs.iter_mut().find(|j| j.id == id) {
                j.done = played(results);
                j.report.get_or_insert_with(Report::default).results = Some(results.to_string());
            }
            self.save(&st);
            Ok(())
        };
        let results = crate::matches::play(setup, kept, &stop, &done)?;
        Ok(played(&results))
    }

    /// The Library a Route names: `main` is the main Library, other names sit beside it.
    pub fn library_of(&self, name: &str) -> PathBuf {
        self.library.with_file_name(format!("{name}.bragd"))
    }

    /// The Strip rule of each Source's Route to `library`, by the Source's id.
    fn rules_for(&self, library: &Path) -> BTreeMap<String, StripRule> {
        self.sources()
            .into_iter()
            .filter_map(|(a, o, _)| Some((a.id, o.routes.iter().find(|r| self.library_of(&r.library) == library)?.rule()?.clone())))
            .collect()
    }

    fn set_report(&self, id: u64, report: Report) {
        if let Some(j) = self.lock().jobs.iter_mut().find(|j| j.id == id) {
            j.report = Some(report);
        }
    }

    /// The folder of a Source's downloads.
    pub fn source_dir(&self, source: &str) -> PathBuf {
        self.dir.join("sources").join(folder_name(source))
    }

    /// `Work::Strip`: the Games stripped from downloads and the Libraries, or that would be.
    fn strip(&self, id: u64, source: &str, dry_run: bool) -> Result<u64, String> {
        let (_, o, _) = self.sources().into_iter().find(|(a, _, _)| a.id == source).ok_or_else(|| format!("no Source {source}"))?;
        if !o.routes.iter().any(|r| r.rule().is_some()) {
            return Err(format!("{source} has no Strip rule"));
        }
        // A download keeps what some Route keeps: all of it while one Route keeps everything.
        let rules: Option<Vec<&StripRule>> = o.routes.iter().map(|r| r.rule()).collect();
        let stop = || self.should_stop(id);
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.source_dir(source))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && bragd_library::stream::streams(p) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
            .collect();
        files.sort();
        let mut report = Report::default();
        for (n, f) in files.iter().enumerate() {
            if o.after_import == AfterImport::Delete {
                let len = std::fs::metadata(f).map_or(0, |m| m.len());
                if !dry_run {
                    std::fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?;
                }
                report.removed.push((f.clone(), len));
            } else if let Some(rules) = &rules {
                match strip::rewrite(f, rules, dry_run, max_ratio(), &stop) {
                    Ok(r) => report.files.push(r),
                    // A file its Source keeps giving broken stays as it came; the others go on.
                    Err(e) if !stop() && !local_fault(&e) => crate::note(format_args!("{} is left as it came: {e}", f.display())),
                    Err(e) => return Err(format!("{}: {e}", f.display())),
                }
            }
            self.progress(id, n as u64 + 1, Some(files.len() as u64));
        }
        let mut pruned = Pruned { dry_run, ..Default::default() };
        for r in o.routes.iter().filter(|r| r.rule().is_some()) {
            let library = self.library_of(&r.library);
            let p = self.open_library(&library)?.prune(&self.rules_for(&library), dry_run, Some(source), &stop, &mut |n, of| self.progress(id, n, Some(of))).map_err(|e| e.to_string())?;
            (pruned.games, pruned.of, pruned.bytes) = (pruned.games + p.games, pruned.of + p.of, pruned.bytes + p.bytes);
            pruned.cancelled |= p.cancelled;
        }
        let games = pruned.games + report.files.iter().map(|f| f.stripped).sum::<u64>();
        report.library = Some(pruned);
        self.set_report(id, report);
        Ok(games)
    }

    /// Where Bragd keeps things, by `cfg`; None when the system names no data or cache folder.
    pub fn places(&self, cfg: &Config) -> Option<disk::Places> {
        Some(disk::Places {
            libraries: self.library.parent().map(Path::to_path_buf).unwrap_or_default(),
            helper: self.dir.clone(),
            sources: self.sources().into_iter().map(|(a, _, _)| (a.id.clone(), self.source_dir(&a.id))).collect(),
            tablebases: cfg.tablebase_folder()?,
            cache: bragd_core::dirs::app_cache()?,
            positions: bragd_positions::Store::path()?,
            data: bragd_core::dirs::app_data()?,
        })
    }

    /// What Bragd keeps on disk at `places`, against the limits in `cfg`: nothing when there
    /// are no places.
    fn report(&self, cfg: &Config, images: &[(String, u64)]) -> disk::Report {
        self.places(cfg).map(|p| disk::report(&p, &cfg.disk, images, &disk::free_space)).unwrap_or_default()
    }

    /// What Bragd keeps on disk now, against the limits in `cfg`, with a notice for each
    /// Source Disk watch holds back.
    pub fn disk_report(&self, cfg: &Config) -> disk::Report {
        self.notices(self.report(cfg, &(self.images)()))
    }

    /// `r` with a notice for each Source Disk watch holds back.
    fn notices(&self, mut r: disk::Report) -> disk::Report {
        for (a, o, m) in self.sources() {
            if m.paused {
                r.crossed.push(Crossed { id: format!("disk:paused:{}", a.id), item: Some(format!("downloads:{}", a.id)), key: "notice.disk_fetch_paused".into(), args: vec![("source".into(), a.name.clone())] });
            }
            if let Some(size) = m.too_big {
                let args = vec![("source".into(), a.name), ("size".into(), bragd_core::i18n::bytes(size)), ("cap".into(), bragd_core::i18n::bytes(sources::cap(&o, &m)))];
                r.crossed.push(Crossed { id: format!("download:too_big:{}", a.id), item: Some(format!("downloads:{}", a.id)), key: "notice.download_too_big".into(), args });
            }
        }
        r
    }

    /// The limits crossed at the last check (`check_disk`).
    pub fn crossed(&self) -> Vec<Crossed> {
        self.crossed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Checks the disk against the limits in `cfg` at `now` (Unix seconds). For each Source a
    /// crossed limit counts against (its downloads' own, or the total or the free space, which
    /// count against all), it does what the user allowed (`sources::Auto`): deletes its oldest
    /// downloads beyond its limit, holds its fetches back until the disk is within the limits
    /// again, and queues its Strip rule, at most once a day. The report after that.
    pub fn check_disk(&self, cfg: &Config, now: u64) -> disk::Report {
        const DAY: u64 = 86_400;
        // The runtime is asked about the images once a check, and the folders walked again
        // only when a download was deleted.
        let images = (self.images)();
        let before = self.report(cfg, &images);
        let mut deleted = 0;
        let everyone = before.crossed.iter().any(|c| c.item.is_none());
        for (a, o, m) in self.sources() {
            let item = format!("downloads:{}", a.id);
            let hit = everyone || before.crossed.iter().any(|c| c.item.as_deref() == Some(item.as_str()));
            let strip = hit && o.auto.strip && o.routes.iter().any(|r| r.rule().is_some()) && m.last_auto_strip.is_none_or(|t| now >= t + DAY);
            let paused = hit && o.auto.pause;
            if paused != m.paused || strip {
                let mut st = self.lock();
                let memo = &mut st.sources.entry(a.id.clone()).or_default().memo;
                memo.paused = paused;
                if strip {
                    memo.last_auto_strip = Some(now);
                }
                self.save(&st);
            }
            if hit && o.auto.delete_oldest {
                deleted += prune(&self.source_dir(&a.id), cfg.disk.items.get(&item).copied().filter(|&c| c > 0).or(o.disk_cap));
            }
            if strip {
                crate::note(format_args!("a disk limit is crossed: the Strip rule of {} is applied", a.id));
                self.add(Work::Strip { source: a.id, dry_run: false });
            }
        }
        let r = self.notices(if deleted > 0 { self.report(cfg, &images) } else { before });
        *self.crossed.lock().unwrap_or_else(|e| e.into_inner()) = r.crossed.clone();
        r
    }

    /// What is new at `source`, or only `game` (its address or id), which leaves what the
    /// Source remembers as it was.
    fn fetch(&self, id: u64, source: &str, game: Option<&str>) -> Result<u64, String> {
        let now = bragd_core::fs::now();
        let kept = self.lock().sources.get(source).cloned().unwrap_or_default();
        let (options, kept_memo) = (kept.options, kept.memo);
        let mut memo = kept_memo.clone();
        // Found before anything is stored: a mistyped id leaves no entry behind for good.
        let src = (!source.starts_with(sources::CUSTOM) || options.is_some())
            .then(|| sources::find(source, &options.as_ref().map(|o| o.url.clone()).unwrap_or_default()))
            .flatten()
            .ok_or_else(|| format!("no Source {source}"))?;
        if game.is_none() {
            let mut st = self.lock();
            st.sources.entry(source.into()).or_default().memo.last_try = Some(now);
            self.save(&st);
        }
        memo.last_try = Some(now);
        let options = options.unwrap_or_else(|| src.about().defaults());
        let dir = self.source_dir(source);
        let stop = || self.should_stop(id);
        let cap = sources::cap(&options, &memo);
        // The size the server gave for a download over the cap, for the user to say yes to.
        let mut too_big = None;
        let mut short: Vec<Short> = vec![];
        let got = (|| {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut cx = Cx { net: self.net.as_ref(), dir: &dir, cap, memo: &mut memo, options: &options, stop: &stop, progress: &mut |b| self.progress(id, b, None) };
            let files = match game {
                Some(g) => src.one(&mut cx, g).map(|f| vec![f]),
                None => src.fetch(&mut cx),
            }
            .map_err(|e| {
                too_big = crate::net::TooBig::of(&e).and_then(|t| t.size);
                e.to_string()
            })?;
            if let Some(list) = bragd_clubs::lists::LISTS.iter().find(|l| l.id == source) {
                let db = bragd_clubs::lists::path().ok_or("no data folder")?;
                return bragd_clubs::lists::import_with(&db, list.id, |each| bragd_clubs::lists::read_all(list, &files, each)).map_err(|e| format!("{}: {e}", list.id));
            }
            let mut libraries = options.routes.iter().map(|r| self.open_library(&self.library_of(&r.library))).collect::<Result<Vec<_>, _>>()?;
            let mut read = 0;
            for f in &files {
                let mut routes: Vec<(&mut Library, Option<&StripRule>)> = libraries.iter_mut().zip(&options.routes).map(|(l, r)| (l, r.rule())).collect();
                let got = match bragd_library::library::import_routes(f, source, &mut routes, &stop, &mut |_, p| self.progress(id, p.read as u64, None)) {
                    Ok(all) => all.into_iter().next().unwrap_or_default(),
                    // Nothing in it could be read: the Source's other files still come in.
                    Err(Error::Io(e)) if !local_fault(&e) => Progress { error: Some(e.to_string()), ..Default::default() },
                    Err(e) => return Err(format!("{}: {e}", f.display())),
                };
                read += got.read as u64;
                short.extend(Short::of(f, &got));
                if stop() {
                    return Err("stopped".to_string());
                }
            }
            // The Games are in their Libraries now: the downloads stay, shrink to what some Route
            // keeps, or go, as the user chose.
            let rules: Option<Vec<&StripRule>> = options.routes.iter().map(|r| r.rule()).collect();
            let is_short = |f: &Path| short.iter().any(|s| f.file_name().is_some_and(|n| n.to_string_lossy() == s.file));
            let retries = game.is_none() && kept_memo.retries(&short);
            for f in &files {
                if retries {
                    // The next fetch asks for all of these again: only a file that came short is
                    // downloaded again, the others are read from here.
                    if is_short(f) {
                        std::fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?;
                    }
                    continue;
                }
                match (options.after_import, &rules) {
                    // Written again, it would lose what could not be read.
                    (AfterImport::Strip, _) if is_short(f) => {}
                    (AfterImport::Delete, _) => std::fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?,
                    (AfterImport::Strip, Some(rules)) => {
                        strip::rewrite(f, rules, false, max_ratio(), &stop).map_err(|e| format!("{}: {e}", f.display()))?;
                    }
                    _ => {}
                }
            }
            Ok(read)
        })();
        prune(&dir, options.disk_cap);
        let again = game.is_none() && got.is_ok() && (kept_memo.retries(&short) || !short.is_empty() && source.starts_with(sources::CUSTOM));
        if got.is_ok() && !short.is_empty() {
            self.set_report(id, Report { short: short.clone(), again, ..Default::default() });
        }
        if game.is_some() {
            return got;
        }
        let mut st = self.lock();
        let kept = &mut st.sources.entry(source.into()).or_default().memo;
        match &got {
            // What was read stays; the memo does not, or the missing Games were never asked for
            // again. The next try is in an hour, as after an error (`sources::due`).
            Ok(_) if kept_memo.retries(&short) => {
                (kept.last_error, kept.too_big, kept.short, kept.short_tries) = (None, None, short, kept_memo.short_tries + 1);
            }
            Ok(_) => {
                *kept = Memo { last_fetch: Some(now), last_try: Some(now), last_error: None, too_big: None, allowed: None, short, short_tries: 0, ..memo };
            }
            Err(e) => {
                // A download over its cap is the too-big notice, not an error.
                kept.last_error = too_big.is_none().then(|| e.clone());
                kept.too_big = too_big;
            }
        }
        self.save(&st);
        got
    }

    /// The worker: runs jobs as they come, and queues the Sources that are due, until `stop`.
    pub fn work(self: Arc<Self>) {
        const CHECK_EVERY: u64 = 3600;
        let mut checked = 0;
        while !self.quit.load(Ordering::Relaxed) {
            // The system is asked only when a Source cares.
            let metered = if self.sources().iter().any(|(_, o, _)| o.enabled && o.only_unmetered) { crate::net::metered() } else { None };
            self.queue_due(bragd_core::fs::now(), metered);
            let ran = self.run_next();
            let now = bragd_core::fs::now();
            // After each job, and once an hour; with the limits as config.toml has them now.
            if ran || now >= checked + CHECK_EVERY {
                checked = now;
                self.check_disk(&Config::load().unwrap_or_default(), now);
            }
            if !ran {
                // Under the lock, so a job added or a stop since is not missed.
                let st = self.lock();
                if !self.quit.load(Ordering::Relaxed) && Self::first_queued(&st, Lane::Main).is_none() {
                    let _ = self.wake.wait_timeout(st, Duration::from_secs(60));
                }
            }
        }
    }

    /// The worker for matches or background analysis (`lane`), beside `work`: one job at a
    /// time, until `stop`.
    pub fn work_lane(self: Arc<Self>, lane: Lane) {
        while !self.quit.load(Ordering::Relaxed) {
            self.expire(bragd_core::fs::now());
            // Background analysis starts here only inside `[analysis]`, and model jobs only with
            // a model ready: till then they wait in the queue, where a Peer may take them.
            let open = !matches!(lane, Lane::Analysis | Lane::Model) || self.can_take(lane);
            let mine = open && self.run_first(lane);
            if !mine && !self.run_borrowed(lane) {
                let st = self.lock();
                // Held back, it looks again within the minute rather than at once.
                if !self.quit.load(Ordering::Relaxed) && (!open || Self::first_queued(&st, lane).is_none()) {
                    let _ = self.wake.wait_timeout(st, Duration::from_secs(60));
                }
            }
        }
    }

    /// Whether the Helper is leaving.
    pub fn quitting(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    /// Stops the worker: a job running is left to start again with the next Helper.
    pub fn stop(&self) {
        let _st = self.lock();
        self.quit.store(true, Ordering::Relaxed);
        self.wake.notify_all();
    }
}

/// Removes the oldest files in `dir` until they take no more than `cap` bytes: the bytes
/// removed.
fn prune(dir: &Path, cap: Option<u64>) -> u64 {
    let Some(cap) = cap else { return 0 };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort();
    let all: u64 = files.iter().map(|f| f.1).sum();
    let mut total = all;
    for (_, len, path) in files {
        if total <= cap {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
    all - total
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::net::tests::Recorded;
    use crate::sources::Source;
    use crate::sources::tests::zip_of;

    /// Two short games.
    pub const PGN: &str = "[Event \"Fixture\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 1-0\n\n[Event \"Fixture\"]\n[White \"C\"]\n[Black \"D\"]\n[Result \"0-1\"]\n\n1. d4 d5 2. c4 e6 0-1\n";

    pub fn jobs_in(dir: &Path, net: Recorded, battery: Arc<AtomicBool>) -> Arc<Jobs> {
        jobs_with(dir, &bragd_core::dirs::app_data().unwrap(), net, battery)
    }

    /// Jobs with a data folder of their own: a machine of their own for Peers' tests.
    #[cfg(unix)]
    pub fn jobs_in_data(dir: &Path, data: &Path, net: Recorded) -> Arc<Jobs> {
        jobs_with(dir, data, net, Arc::default())
    }

    fn jobs_with(dir: &Path, data: &Path, net: Recorded, battery: Arc<AtomicBool>) -> Arc<Jobs> {
        Jobs::open(dir, data, Box::new(net), dir.join("lib/main.bragd"), vec!["twic".into(), "lichess".into()], Box::new(move || battery.load(Ordering::Relaxed)), Box::new(|| vec![("bragd-stockfish:17.1".into(), 1000)]))
    }

    fn count(lib: &Path) -> u64 {
        Library::open(lib).unwrap().count().unwrap()
    }

    /// A match between two engines added by their path (shell scripts that never name a
    /// move, `0000`): each loses the Game it starts, both Games go into the Library, and the
    /// job keeps the results. It runs beside the other jobs, never taken by their worker.
    #[cfg(unix)]
    #[test]
    fn a_match_plays_its_games_into_a_library() {
        use bragd_engines::matches::{Kind, Setup};
        let d = crate::tests::Dir::new("match");
        let script = "while read l; do case \"$l\" in uci) echo 'id name Fake'; echo uciok;; isready) echo readyok;; go*) echo 'bestmove 0000';; quit) exit 0;; esac; done";
        let mut keys = vec![];
        for k in ["fake-a", "fake-b"] {
            let p = bragd_engines::fake_program(&d.0, k, script);
            let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
            Config::save_value(&["engines", "added", k], "chess".into()).unwrap();
            Config::save_value(&["engines", "paths", k], p.display().to_string().as_str().into()).unwrap();
            keys.push(k.to_string());
        }
        let library = d.0.join("lib/matches.bragd");
        let setup = Setup { variant: "chess".into(), engines: keys, kind: Kind::Gauntlet, rounds: 1, limit: bragd_engines::Limit::Time(100), clock: None, parallel: 2, book: None, book_depth: 8, adjudication: Default::default(), library: library.clone(), seed: 7 };
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let id = jobs.add(Work::Match { setup });
        assert!(!jobs.run_next(), "the other jobs' worker leaves a match alone");
        assert!(jobs.run_first(Lane::Matches));
        let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((j.status, j.error.clone(), j.done, j.total), (Status::Done, None, 2, Some(2)));
        assert_eq!(j.report.unwrap().results.as_deref(), Some("00"));
        // Two Games of no moves are one Game, as a Library keeps Duplicates: both its Sources stay.
        assert_eq!(count(&library), 1);
        let lib = Library::open(&library).unwrap();
        assert_eq!(lib.sources(1).unwrap().len(), 2);
        let g = lib.stored(1).unwrap();
        assert_eq!((g.result.as_str(), g.headers["Termination"].as_str()), ("0-1", Some("no move")));
    }

    /// Held while a test writes config.toml: two tests writing it at once lose an entry.
    #[cfg(unix)]
    pub(crate) static CONFIG: Mutex<()> = Mutex::new(());

    /// A fake UCI engine added by its path for chess, `Fake 2.0`, that finds `e2e4` at depth 20.
    #[cfg(unix)]
    /// The caller holds `CONFIG`.
    pub(crate) fn fake_analyst(d: &Path, key: &str) {
        let script = "while read l; do case \"$l\" in uci) echo 'id name Fake 2.0'; echo uciok;; isready) echo readyok;; go*) echo 'info depth 20 score cp 31 pv e2e4 e7e5'; echo 'bestmove e2e4';; quit) exit 0;; esac; done";
        let p = bragd_engines::fake_program(d, key, script);
        Config::save_value(&["engines", "added", key], "chess".into()).unwrap();
        Config::save_value(&["engines", "paths", key], p.display().to_string().as_str().into()).unwrap();
    }

    pub(crate) fn analyse_job(engine: &str, keys: &[(u64, u32)], min: &str, low: bool) -> bragd_positions::queue::Job {
        use bragd_positions::queue::{Job, Per, Spot};
        let spots = keys.iter().map(|&(key, count)| Spot { key, setup: bragd_gamefiles::chess::pgn::START.into(), moves: vec![], count }).collect();
        Job::new("chess", "chess", engine, Some(min.into()), Per::Depth(20), spots, low, "test")
    }

    /// A Peer is lent first the jobs of Engines it runs from their image, so it answers with the
    /// same Edition as every other machine; the jobs asked for still go before those from Games opened.
    /// An Ur table is made on the matches' worker; one for a Variant that is not Ur's fails,
    /// and one cancelled while it runs stops before it writes anything.
    #[cfg(unix)]
    #[test]
    fn an_ur_table_runs_beside_the_other_jobs_and_stops_when_cancelled() {
        let d = crate::tests::Dir::new("ur-table");
        let data = d.0.join("data");
        let jobs = jobs_in_data(&d.0, &data, Recorded::default());
        let chess = jobs.add(Work::UrTable { variant: "chess".into() });
        assert!(!jobs.run_next(), "the other jobs' worker leaves a table alone");
        assert!(jobs.run_first(Lane::Matches));
        assert_eq!(jobs.list().into_iter().find(|j| j.id == chess).unwrap().status, Status::Failed);
        let blitz = jobs.add(Work::UrTable { variant: "ur-blitz".into() });
        let worker = { let jobs = jobs.clone(); std::thread::spawn(move || jobs.run_first(Lane::Matches)) };
        while !jobs.list().iter().any(|j| j.id == blitz && j.status == Status::Running) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(jobs.cancel(blitz));
        assert!(worker.join().unwrap());
        assert_eq!(jobs.list().into_iter().find(|j| j.id == blitz).unwrap().status, Status::Cancelled);
        assert!(!bragd_engines::ur_table::path_in(&data, bragd_games::ur_rules("ur-blitz").unwrap()).exists());
    }

    /// A Slice's Commentary jobs are queued with one write of `state.json`, not one each.
    #[test]
    fn a_batch_of_jobs_is_saved_once() {
        let d = crate::tests::Dir::new("add-all");
        let jobs = jobs_with(&d.0, &d.0.join("data"), Recorded::default(), Arc::default());
        let before = jobs.saves.load(Ordering::Relaxed);
        let works: Vec<Work> = (0..1000).map(|key| Work::Commentary { family: "chess".into(), variant: "chess".into(), key, mv: "e2e4".into(), language: "en-GB".into(), facts: "facts".into() }).collect();
        let ids = jobs.add_all(works);
        assert_eq!(jobs.saves.load(Ordering::Relaxed) - before, 1);
        assert_eq!(ids.len(), 1000);
        assert_eq!(jobs.list().iter().filter(|j| j.status == Status::Queued).map(|j| j.id).collect::<Vec<_>>(), ids);
    }

    #[test]
    fn a_peer_is_lent_the_jobs_of_its_container_engines_first() {
        let d = crate::tests::Dir::new("lend");
        let jobs = jobs_with(&d.0, &d.0.join("data"), Recorded::default(), Arc::default());
        let native = jobs.add(Work::Analyse { job: analyse_job("stockfish", &[(1, 1)], "", false) });
        let low = jobs.add(Work::Analyse { job: analyse_job("fairy-stockfish", &[(2, 1)], "", true) });
        let boxed = jobs.add(Work::Analyse { job: analyse_job("fairy-stockfish", &[(3, 1)], "", false) });
        let lent = |containers: &[String]| jobs.lend("p", "P", Lane::Analysis, containers, 0).map(|(id, _)| id);
        let fairy = ["fairy-stockfish".to_string()];
        assert_eq!(lent(&fairy), Some(boxed));
        assert_eq!(lent(&fairy), Some(native));
        assert_eq!(lent(&[]), Some(low));
    }

    /// Issue 468: a job too big for the reply is not lent (it would never arrive, and sit lent
    /// for the lease); the next one is, and the big one waits for this machine's own worker.
    #[test]
    fn a_job_too_big_for_the_reply_is_not_lent() {
        let d = crate::tests::Dir::new("lend-big");
        let jobs = jobs_with(&d.0, &d.0.join("data"), Recorded::default(), Arc::default());
        let keys: Vec<(u64, u32)> = (1..60_000).map(|k| (k, 1)).collect();
        let big = jobs.add(Work::Analyse { job: analyse_job("stockfish", &keys, "", false) });
        assert!(serde_json::to_vec(&jobs.list().into_iter().find(|j| j.id == big).unwrap().work).unwrap().len() as u64 > bragd_peers::REPLY_MAX);
        let small = jobs.add(Work::Analyse { job: analyse_job("stockfish", &[(1, 1)], "", false) });
        assert_eq!(jobs.lend("p", "P", Lane::Analysis, &[], 0).map(|(id, _)| id), Some(small));
        assert_eq!(jobs.lend("p", "P", Lane::Analysis, &[], 0), None);
        assert_eq!(jobs.list().into_iter().find(|j| j.id == big).unwrap().status, Status::Queued);
    }

    /// Background analysis takes the jobs asked for before those from Games opened, the most
    /// frequent positions first, skips what the store answers already, and keeps each result
    /// with its exact Edition. An Edition older than the job's minimum does not answer.
    #[cfg(unix)]
    #[test]
    fn background_analysis_fills_the_position_store() {
        use bragd_positions::{Edition, Evaluation, Score, Store};
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let d = crate::tests::Dir::new("analyse");
        // The store is the test home's, kept between runs: keys of this run's own.
        let k = |n: u64| (u64::from(std::process::id()) << 32) | n;
        fake_analyst(&d.0, "fake-analyst");
        let mut store = Store::open(&Store::path().unwrap()).unwrap();
        let fake = |version: &str| Edition { engine: "fake-analyst".into(), version: version.into(), network: None, image: None };
        let had = Evaluation { family: "chess".into(), variant: "chess".into(), key: k(2), edition: fake("Fake 2.0"), score: Score::Cp(-5), depth: 25, line: "d2d4".into(), time: 1, second: None };
        store.put(&had).unwrap();
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let low = jobs.add(Work::Analyse { job: analyse_job("fake-analyst", &[(k(9), 1)], "", true) });
        let id = jobs.add(Work::Analyse { job: analyse_job("fake-analyst", &[(k(1), 1), (k(2), 5), (k(3), 3)], "Fake 2", false) });
        assert!(!jobs.run_next(), "the other jobs' worker leaves analysis alone");
        assert!(jobs.run_first(Lane::Analysis));
        let find = |id| jobs.list().into_iter().find(|j| j.id == id).unwrap();
        let j = find(id);
        assert_eq!((j.status, j.error.clone(), j.done, j.total), (Status::Done, None, 3, Some(3)));
        assert!(j.report.unwrap().left.is_some());
        assert_eq!(find(low).status, Status::Queued, "a Game opened waits for the jobs asked for");
        let shown = |key| store.shown("chess", "chess", key, "fake-analyst").unwrap().unwrap();
        for key in [k(1), k(3)] {
            let e = shown(key);
            assert_eq!((e.edition, e.depth, e.score, e.line.as_str()), (fake("Fake 2.0"), 20, Score::Cp(31), "e2e4 e7e5"));
        }
        assert_eq!(shown(k(2)), had, "answered already: not analysed again");
        let old = jobs.add(Work::Analyse { job: analyse_job("fake-analyst", &[(k(4), 1)], "Fake 3", false) });
        assert!(jobs.run_first(Lane::Analysis));
        let j = find(old);
        assert_eq!(j.status, Status::Failed);
        assert!(j.error.unwrap().contains("Fake 2.0"));
        assert!(store.shown("chess", "chess", k(4), "fake-analyst").unwrap().is_none());
    }

    /// On the battery, background analysis waits until the machine is plugged in.
    #[cfg(unix)]
    #[test]
    fn background_analysis_waits_on_the_battery() {
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let d = crate::tests::Dir::new("analyse-battery");
        fake_analyst(&d.0, "fake-analyst-b");
        let battery = Arc::new(AtomicBool::new(true));
        let jobs = jobs_in(&d.0, Recorded::default(), battery.clone());
        let id = jobs.add(Work::Analyse { job: analyse_job("fake-analyst-b", &[((u64::from(std::process::id()) << 32) | 0xBA77, 1)], "", false) });
        let runner = {
            let jobs = jobs.clone();
            std::thread::spawn(move || jobs.run_first(Lane::Analysis))
        };
        let until = std::time::Instant::now() + Duration::from_secs(30);
        while !jobs.analysis_waits.load(Ordering::Relaxed) {
            assert!(std::time::Instant::now() < until, "it never waited");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(jobs.list().into_iter().find(|j| j.id == id).unwrap().done, 0);
        assert!(!jobs.busy(), "waiting, it does not keep the Helper from leaving");
        battery.store(false, Ordering::Relaxed);
        assert!(runner.join().unwrap());
        let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((j.status, j.done), (Status::Done, 1));
        assert!(!jobs.analysis_waits.load(Ordering::Relaxed));
    }

    /// Outside the hours config.toml's `[analysis]` gives, background analysis waits, and
    /// runs once they allow it.
    #[cfg(unix)]
    #[test]
    fn background_analysis_waits_outside_its_hours() {
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let d = crate::tests::Dir::new("analyse-hours");
        fake_analyst(&d.0, "fake-analyst-h");
        let hours = |from: u64, until: u64| {
            Config::save_value(&["analysis", "from_hour"], (from as i64).into()).unwrap();
            Config::save_value(&["analysis", "until_hour"], (until as i64).into()).unwrap();
        };
        let now = crate::analysis::local_hour();
        hours((now + 1) % 24, (now + 2) % 24);
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let id = jobs.add(Work::Analyse { job: analyse_job("fake-analyst-h", &[((u64::from(std::process::id()) << 32) | 0x4045, 1)], "", false) });
        let runner = {
            let jobs = jobs.clone();
            std::thread::spawn(move || jobs.run_first(Lane::Analysis))
        };
        let until = std::time::Instant::now() + Duration::from_secs(30);
        while !jobs.analysis_waits.load(Ordering::Relaxed) {
            assert!(std::time::Instant::now() < until, "it never waited");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(jobs.list().into_iter().find(|j| j.id == id).unwrap().done, 0);
        hours(0, 24);
        assert!(runner.join().unwrap());
        assert_eq!(jobs.list().into_iter().find(|j| j.id == id).unwrap().status, Status::Done);
    }

    /// A Game opened again is queued once, and only the newest Games opened stay queued.
    #[test]
    fn games_opened_are_queued_once_and_not_without_end() {
        let d = crate::tests::Dir::new("analyse-low");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let first = jobs.add(Work::Analyse { job: analyse_job("x", &[(1, 1)], "", true) });
        assert_eq!(jobs.add(Work::Analyse { job: analyse_job("x", &[(1, 1)], "", true) }), first);
        for k in 2..=LOW_QUEUED as u64 + 1 {
            jobs.add(Work::Analyse { job: analyse_job("x", &[(k, 1)], "", true) });
        }
        let queued: Vec<u64> = jobs.list().iter().filter(|j| j.status == Status::Queued).map(|j| j.id).collect();
        assert_eq!(queued.len(), LOW_QUEUED);
        assert!(!queued.contains(&first), "the oldest gave way");
        // A job asked for never gives way.
        let asked = jobs.add(Work::Analyse { job: analyse_job("x", &[(99, 1)], "", false) });
        jobs.add(Work::Analyse { job: analyse_job("x", &[(100, 1)], "", true) });
        assert!(jobs.list().iter().any(|j| j.id == asked && j.status == Status::Queued));
    }

    #[test]
    fn a_broken_state_is_set_aside_and_an_earlier_one_kept() {
        let d = crate::tests::Dir::new("state-bad");
        let path = d.0.join("state.json");
        std::fs::write(&path, "first {").unwrap();
        let _ = State::load(&path);
        std::fs::write(&path, "second {").unwrap();
        let _ = State::load(&path);
        let mut kept: Vec<String> = std::fs::read_dir(&d.0).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect();
        kept.sort();
        assert_eq!(kept, ["first {", "second {"], "both kept, neither written over");
        // A file that cannot be read is set aside too, not saved over.
        #[cfg(unix)]
        {
            let d = crate::tests::Dir::new("state-unreadable");
            let path = d.0.join("state.json");
            std::fs::create_dir(&path).unwrap();
            let _ = State::load(&path);
            assert!(!path.exists(), "moved aside");
        }
    }

    #[test]
    fn a_state_from_a_newer_bragd_is_never_saved_over() {
        let d = crate::tests::Dir::new("state-newer");
        let newer = format!(r#"{{"format":{},"next_id":9}}"#, FORMAT.version() + 1);
        std::fs::write(d.0.join("state.json"), &newer).unwrap();
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        jobs.add(Work::Fetch { source: "twic".into() });
        assert_eq!(std::fs::read_to_string(d.0.join("state.json")).unwrap(), newer);
    }

    #[test]
    fn fetching_an_unknown_source_stores_nothing() {
        let d = crate::tests::Dir::new("unknown-source");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let id = jobs.add(Work::Fetch { source: "custom:typo".into() });
        assert!(jobs.run_next());
        assert_eq!(jobs.list().into_iter().find(|j| j.id == id).unwrap().status, Status::Failed);
        assert!(!jobs.lock().sources.contains_key("custom:typo"));
        assert!(!jobs.sources().iter().any(|(a, _, _)| a.id == "custom:typo"));
    }

    #[test]
    fn a_rating_list_goes_into_the_rating_lists_not_a_library() {
        let d = crate::tests::Dir::new("ratings");
        let list = &bragd_clubs::lists::LISTS[1];
        let csv = b"\"\"\r\n\"Nr\";\"F\xf8dt\";\"Alder\";\"Navn\";\"Klub\";\"Titel\";\"Rat.\";\"Hur.\";\"Lyn\";\"Fide\";\"Nr\";\"K\"\r\n\"190000001\";\"1980\";\"46\";\"Helper Testesen\";\"K\";\"\";\"1777\";\"\";\"\";\"\";\"\";\"\"\r\n";
        let net = Recorded { files: [(list.url.to_string(), csv.to_vec())].into(), ..Default::default() };
        let jobs = jobs_in(&d.0, net, Arc::default());
        let id = jobs.add(Work::Fetch { source: list.id.into() });
        assert!(jobs.run_next());
        let job = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((job.status, job.error.as_deref()), (Status::Done, None));
        let db = bragd_clubs::lists::path().unwrap();
        let found = bragd_clubs::lists::search(&db, "190000001").unwrap();
        assert_eq!((found[0].player.name.as_str(), found[0].player.rating), ("Helper Testesen", Some(1777)));
        assert!(!d.0.join("lib/main.bragd").exists(), "no Library is made for it");
        assert!(d.0.join(format!("sources/{}/{}", list.id, list.file)).exists());
    }

    /// A zip of one PGN file of `games` games whose checksum is wrong: its last game never comes.
    fn damaged(games: usize) -> Vec<u8> {
        let text: String = (0..games).map(|i| format!("[Event \"E\"]\n[White \"w{i}\"]\n\n1. e4 e5 *\n\n")).collect();
        let mut zip = zip_of(&[("t.pgn", &text)]);
        let at = zip.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        zip[at + 16] ^= 0xff;
        zip
    }

    /// One fetch of TWIC, whose issues from 1500 on are `issues`, by a Helper started on `d`:
    /// the job's report, what the Source remembers, and what was downloaded.
    fn fetch_twic(d: &Path, issues: &[Vec<u8>]) -> (Option<Report>, Memo, Vec<String>) {
        struct Net(Arc<Recorded>);
        impl Fetcher for Net {
            fn get(&self, url: &str, from: u64) -> std::io::Result<crate::net::Got> {
                self.0.get(url, from)
            }
            fn exists(&self, url: &str) -> std::io::Result<bool> {
                self.0.exists(url)
            }
            fn api(&self, url: &str, token: &str, accept: &str) -> std::io::Result<crate::net::Got> {
                self.0.api(url, token, accept)
            }
        }
        let files = (1500..).zip(issues).map(|(n, b)| (sources::TWIC_URL.replace("{issue}", &n.to_string()), b.clone())).collect();
        let net = Arc::new(Recorded { files, ..Default::default() });
        let jobs = Jobs::open(d, d, Box::new(Net(net.clone())), d.join("lib/main.bragd"), vec![], Box::new(|| false), Box::new(Vec::new));
        let id = jobs.add(Work::Fetch { source: "twic".into() });
        assert!(jobs.run_next());
        let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((j.status, j.error), (Status::Done, None));
        let memo = jobs.lock().sources["twic"].memo.clone();
        let got = net.asked.lock().unwrap().iter().filter(|a| a.starts_with("GET")).map(|a| a.split("twic").last().unwrap()[..4].to_string()).collect();
        (j.report, memo, got)
    }

    /// A fetch that came short leaves the Source's memo, so the missing Games are asked for
    /// again: only the damaged file is downloaded again, and once whole the memo moves on.
    #[test]
    fn a_fetch_that_came_short_asks_for_the_file_again() {
        let d = crate::tests::Dir::new("short-again");
        let whole = |n: &str| zip_of(&[("t.pgn", &PGN.replace("Fixture", n))]);
        fetch_twic(&d.0, &[whole("a")]);
        let (report, memo, _) = fetch_twic(&d.0, &[whole("a"), whole("b"), damaged(3), whole("c")]);
        let report = report.unwrap();
        assert!(report.again);
        assert_eq!(report.short.iter().map(|s| (s.file.as_str(), s.read, s.error.is_some())).collect::<Vec<_>>(), [("twic1502g.zip", 2, true)]);
        assert_eq!((memo.last_issue, memo.short_tries, &memo.short), (Some(1500), 1, &report.short));
        let n = count(&d.0.join("lib/main.bragd"));
        assert_eq!(n, 2 + 1, "what was read stays, the same Games of each issue once");
        // It is due again in an hour, not a week.
        let o = Options { enabled: true, ..sources::Twic.about().defaults() };
        assert!(sources::due(&o, &Memo { last_fetch: None, ..memo.clone() }, memo.last_try.unwrap() + 3600));
        let (report, memo, got) = fetch_twic(&d.0, &[whole("a"), whole("b"), whole("new"), whole("c")]);
        assert_eq!(got, ["1502"], "the others are still here");
        assert_eq!((report, memo.last_issue, memo.short_tries, memo.short), (None, Some(1503), 0, vec![]));
    }

    /// A file that is broken at the Source is not fetched for ever: the same fault twice, or a
    /// third file in a row that came short, and the memo goes on without the rest.
    #[test]
    fn a_source_s_broken_file_is_not_fetched_for_ever() {
        let d = crate::tests::Dir::new("short-same");
        assert_eq!(fetch_twic(&d.0, &[damaged(3)]).1.last_issue, None);
        let (report, memo, got) = fetch_twic(&d.0, &[damaged(3)]);
        let report = report.unwrap();
        assert!(!report.again && report.short.len() == 1 && got == ["1500"]);
        assert_eq!((memo.last_issue, memo.short_tries, memo.short.len()), (Some(1500), 0, 1), "still told of");
        assert!(d.0.join("sources/twic/twic1500g.zip").exists(), "kept as it came");
        let (report, memo, got) = fetch_twic(&d.0, &[damaged(3)]);
        assert_eq!((report, got, memo.short), (None, vec![], vec![]));
        // It does not stop the Strip rule from being applied to the rest.
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let mut o = sources::Twic.about().defaults();
        o.routes[0].strip = Some(StripRule { min_rating: Some(3000), ..Default::default() });
        jobs.set_source("twic", o).unwrap();
        jobs.add(Work::Strip { source: "twic".into(), dry_run: false });
        assert!(jobs.run_next());
        let j = jobs.list().pop().unwrap();
        assert_eq!((j.status, j.report.unwrap().library.unwrap().games), (Status::Done, 1), "the three games are one Game");
        assert!(d.0.join("sources/twic/twic1500g.zip").exists());
        let d = crate::tests::Dir::new("short-other");
        let last: Vec<_> = [3, 4, 5].into_iter().map(|n| fetch_twic(&d.0, &[damaged(n)]).1.last_issue).collect();
        assert_eq!(last, [None, None, Some(1500)]);
        // Nothing in it can be read at all: the same.
        let d = crate::tests::Dir::new("short-none");
        let last: Vec<_> = (0..2).map(|_| fetch_twic(&d.0, &[b"<html>".to_vec()]).1.last_issue).collect();
        assert_eq!(last, [None, Some(1500)]);
    }

    #[test]
    fn an_import_that_came_short_is_reported() {
        let d = crate::tests::Dir::new("short-import");
        for ext in ["si4", "sg4", "sn4"] {
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src/chess/scid-test/test").with_extension(ext), d.0.join("t").with_extension(ext)).unwrap();
        }
        let path = d.0.join("t.si4");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let import = || {
            let id = jobs.add(Work::Import { path: path.clone(), library: d.0.join("lib/main.bragd"), source: "file".into() });
            assert!(jobs.run_next());
            let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
            assert_eq!(j.status, Status::Done);
            j.report
        };
        assert_eq!(import(), None, "a whole file");
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(1592 / 2).unwrap();
        assert_eq!(import().unwrap().short, [Short { file: "t.si4".into(), read: 13, missing: 17, ..Default::default() }]);
    }

    #[test]
    fn a_custom_url_is_fetched_unpacked_and_imported_into_the_library() {
        let d = crate::tests::Dir::new("custom");
        let url = "https://example.org/club/games.zip?x=1";
        let net = Recorded { files: [(url.to_string(), zip_of(&[("club.pgn", PGN)]))].into(), ..Default::default() };
        let jobs = jobs_in(&d.0, net, Arc::default());
        let mut o = sources::find("custom:club", url).unwrap().about().defaults();
        assert!(jobs.set_source("custom:club", o.clone()).is_err(), "no address");
        o.url = url.into();
        o.enabled = true;
        jobs.set_source("custom:club", o).unwrap();
        assert!(jobs.sources().iter().any(|(a, o, _)| a.id == "custom:club" && o.enabled));
        let id = jobs.add(Work::Fetch { source: "custom:club".into() });
        assert!(jobs.run_next());
        let job = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((job.status, job.error.as_deref()), (Status::Done, None));
        let lib = d.0.join("lib/main.bragd");
        assert_eq!(count(&lib), 2);
        let l = Library::open(&lib).unwrap();
        assert_eq!(l.sources(1).unwrap()[0].0, "custom:club");
        // The zip stays as it came, and nothing was unpacked beside it; the fetch is remembered.
        let src = d.0.join("sources/custom_3aclub");
        assert_eq!(std::fs::read_dir(&src).unwrap().count(), 1);
        assert!(src.join("games.zip").exists());
        let memo = jobs.lock().sources["custom:club"].memo.clone();
        assert!(memo.last_fetch.is_some() && memo.last_error.is_none());
        // Fetched again: the same Games, merged into themselves.
        jobs.add(Work::Fetch { source: "custom:club".into() });
        jobs.run_next();
        assert_eq!(count(&lib), 2);
        // Removed: no longer listed, its downloads gone, its Games kept. A built-in one stays.
        let queued = jobs.add(Work::Fetch { source: "custom:club".into() });
        assert!(jobs.remove_source("custom:club").is_err(), "a fetch is queued");
        jobs.cancel(queued);
        jobs.remove_source("custom:club").unwrap();
        assert!(!jobs.sources().iter().any(|(a, _, _)| a.id == "custom:club"));
        assert!(!src.exists());
        assert_eq!(count(&lib), 2);
        assert!(jobs.remove_source("twic").is_err() && jobs.remove_source("custom:club").is_err());
    }

    #[test]
    fn a_custom_url_left_half_fetched_is_fetched_whole_next_time() {
        let d = crate::tests::Dir::new("custom-part");
        let url = "https://example.org/club/games.pgn";
        let net = Recorded { files: [(url.to_string(), PGN.as_bytes().to_vec())].into(), ranges: true, ..Default::default() };
        let jobs = jobs_in(&d.0, net, Arc::default());
        let mut o = sources::find("custom:club", url).unwrap().about().defaults();
        o.url = url.into();
        jobs.set_source("custom:club", o).unwrap();
        // What an older version of the file left when its fetch stopped.
        let src = d.0.join("sources/custom_3aclub");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("games.pgn.part"), "[Event \"Old version, longer than the head\"]\n").unwrap();
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        assert_eq!(std::fs::read_to_string(src.join("games.pgn")).unwrap(), PGN);
    }

    #[test]
    fn a_job_running_when_the_helper_stopped_runs_again() {
        let d = crate::tests::Dir::new("resume");
        let pgn = d.0.join("a.pgn");
        std::fs::write(&pgn, PGN).unwrap();
        let lib = d.0.join("lib/main.bragd");
        let job = |id, path: &Path| Job { id, work: Work::Import { path: path.into(), library: lib.clone(), source: "file".into() }, status: Status::Running, done: 1, total: None, error: None, resumed: 0, report: None, lent: None, from: None };
        let st = State { next_id: 2, jobs: vec![job(1, &pgn), job(2, &d.0.join("gone.pgn"))], sources: BTreeMap::new() };
        std::fs::write(d.0.join("state.json"), serde_json::to_vec(&st).unwrap()).unwrap();
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        assert!(jobs.list().iter().all(|j| j.status == Status::Queued && j.resumed == 1));
        while jobs.run_next() {}
        let list = jobs.list();
        assert_eq!((list[0].status, list[0].done), (Status::Done, 2));
        assert_eq!(count(&lib), 2);
        // One whose file has gone is reported, not lost.
        assert_eq!(list[1].status, Status::Failed);
        assert!(list[1].error.as_deref().unwrap().contains("gone.pgn"));
        // And all of it is in state.json for the next Helper.
        assert_eq!(State::load(&d.0.join("state.json")).0.jobs, list);
    }

    #[test]
    fn due_sources_are_queued_once() {
        let d = crate::tests::Dir::new("due");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        assert!(jobs.queue_due(1_000_000, None).is_empty(), "nothing is on");
        for id in ["twic", "pychess"] {
            let mut o = sources::find(id, "").unwrap().about().defaults();
            o.enabled = true;
            o.only_unmetered = true;
            jobs.set_source(id, o).unwrap();
        }
        assert!(jobs.queue_due(1_000_000, Some(true)).is_empty(), "metered");
        assert_eq!(jobs.queue_due(1_000_000, Some(false)).len(), 1, "TWIC, not pychess, which is not fetched yet");
        assert!(jobs.queue_due(1_000_000, None).is_empty(), "already queued");
        assert!(jobs.set_source("nope", sources::Twic.about().defaults()).is_err());
    }

    /// Offline (`BRAGD_OFFLINE`), no Source is queued on its schedule.
    #[test]
    fn offline_queues_no_source() {
        let d = crate::tests::Dir::new("offline");
        let jobs = jobs_in(&d.0, Recorded { offline: true, ..Default::default() }, Arc::default());
        let mut o = sources::Twic.about().defaults();
        o.enabled = true;
        jobs.set_source("twic", o).unwrap();
        assert!(jobs.queue_due(1_000_000, Some(false)).is_empty());
    }

    #[test]
    fn cancel_and_battery() {
        let d = crate::tests::Dir::new("cancel");
        let pgn = d.0.join("a.pgn");
        std::fs::write(&pgn, PGN).unwrap();
        let battery = Arc::new(AtomicBool::new(true));
        let jobs = jobs_in(&d.0, Recorded::default(), battery.clone());
        let lib = d.0.join("lib/main.bragd");
        let a = jobs.add(Work::Import { path: pgn.clone(), library: lib.clone(), source: "file".into() });
        let b = jobs.add(Work::Dedupe { library: lib.clone() });
        assert!(jobs.cancel(b));
        // On the battery the import waits, paused.
        let worker = {
            let jobs = jobs.clone();
            std::thread::spawn(move || while jobs.run_next() {})
        };
        let wait = std::time::Instant::now();
        while !jobs.paused.load(Ordering::Relaxed) {
            assert!(wait.elapsed() < Duration::from_secs(60), "never paused");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!jobs.busy(), "paused work does not keep the Helper");
        assert_eq!(count(&lib), 0);
        battery.store(false, Ordering::Relaxed);
        worker.join().unwrap();
        let list = jobs.list();
        assert_eq!(list.iter().map(|j| (j.id, j.status)).collect::<Vec<_>>(), [(a, Status::Done), (b, Status::Cancelled)]);
        assert_eq!(count(&lib), 2);
        assert!(!jobs.cancel(a), "finished");
    }

    #[test]
    fn downloads_are_pruned_to_the_cap() {
        let d = crate::tests::Dir::new("prune");
        for (i, n) in ["old", "mid", "new"].iter().enumerate() {
            let p = d.0.join(n);
            std::fs::write(&p, [0u8; 10]).unwrap();
            let t = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        prune(&d.0, Some(20));
        assert!(!d.0.join("old").exists() && d.0.join("mid").exists() && d.0.join("new").exists());
        prune(&d.0, None);
        assert!(d.0.join("mid").exists());
    }

    /// A strong Game (both 2500) and a weak one (both 1200).
    const RATED: &str = "[White \"Strong\"]\n[WhiteElo \"2500\"]\n[BlackElo \"2500\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 1-0\n\n[White \"Weak\"]\n[WhiteElo \"1200\"]\n[BlackElo \"1200\"]\n[Result \"0-1\"]\n\n1. d4 d5 2. c4 e6 0-1\n";

    fn strong() -> StripRule {
        StripRule { min_rating: Some(2000), ..Default::default() }
    }

    fn games_in(path: &Path) -> u64 {
        bragd_library::stream::file_games(path, 50, &|| false, &mut |_, _, _, _| true).unwrap().games
    }

    /// A custom URL Source of RATED, set up with its options changed by `set`.
    fn club(d: &Path, set: impl FnOnce(&mut Options)) -> Arc<Jobs> {
        let url = "https://example.org/club.zip";
        let net = Recorded { files: [(url.to_string(), zip_of(&[("club.pgn", RATED)]))].into(), ..Default::default() };
        let jobs = jobs_in(d, net, Arc::default());
        let mut o = sources::find("custom:club", url).unwrap().about().defaults();
        o.url = url.into();
        set(&mut o);
        jobs.set_source("custom:club", o).unwrap();
        jobs
    }

    fn run(jobs: &Jobs, work: Work) -> Job {
        let id = jobs.add(work);
        while jobs.run_next() {}
        let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!((j.status, j.error.as_deref()), (Status::Done, None), "{:?}", j.work);
        j
    }

    /// Issue 752: *Analyse in background* counts a Slice's positions as a job of its own, with
    /// how many Games of how many, then queues one analysis job per Variant and Engine.
    #[test]
    fn a_slice_is_counted_as_a_job_that_queues_its_analysis() {
        let d = crate::tests::Dir::new("slice-analyse");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::default());
        let (lib, pgn) = (d.0.join("lib/main.bragd"), d.0.join("two.pgn"));
        std::fs::write(&pgn, PGN).unwrap();
        std::fs::create_dir_all(d.0.join("lib")).unwrap();
        let mut l = Library::open(&lib).unwrap();
        l.import(&pgn, "mine", &|| false, &mut |_| {}).unwrap();
        l.save_slice("All", &bragd_library::slice::Query::default()).unwrap();
        let chosen = vec![crate::analysis::Chosen { engine: "stockfish".into(), min_version: String::new() }];
        let j = run(&jobs, Work::SliceAnalyse { library: lib, slice: "All".into(), family: "chess".into(), engines: chosen, per: bragd_positions::queue::Per::Depth(9), top: 5 });
        assert_eq!((j.done, j.total), (2, Some(2)), "2 Games counted");
        assert_eq!(j.report.and_then(|r| r.queued), Some(1), "one job queued");
        let queued: Vec<_> = jobs.list().into_iter().filter_map(|j| match j.work { Work::Analyse { job } => Some(job), _ => None }).collect();
        assert_eq!(queued.len(), 1);
        assert_eq!((queued[0].engine.as_str(), queued[0].about.as_str(), queued[0].spots.len()), ("stockfish", "All", 5));
    }

    #[test]
    fn a_fetch_strips_as_it_imports_and_shrinks_its_download() {
        let d = crate::tests::Dir::new("strip-fetch");
        let jobs = club(&d.0, |o| {
            o.routes = vec![sources::Route { strip: Some(strong()), library: sources::MAIN.into() }];
            o.after_import = AfterImport::Strip;
        });
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        assert_eq!(count(&d.0.join("lib/main.bragd")), 1, "the weak Game was never stored");
        assert_eq!(games_in(&d.0.join("sources/custom_3aclub/club.zip")), 1, "nor kept in the download");
        // Deleted once imported, when the user says so.
        let d = crate::tests::Dir::new("delete-fetch");
        let jobs = club(&d.0, |o| o.after_import = AfterImport::Delete);
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        assert_eq!(count(&d.0.join("lib/main.bragd")), 2);
        assert_eq!(std::fs::read_dir(d.0.join("sources/custom_3aclub")).unwrap().count(), 0);
    }

    #[test]
    fn a_strip_rule_is_tried_first_then_applied_and_spares_what_another_source_wants() {
        let d = crate::tests::Dir::new("strip-job");
        let jobs = club(&d.0, |_| {});
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        // A file of the user's own has the weak Game too.
        let mine = d.0.join("mine.pgn");
        std::fs::write(&mine, RATED.split("\n\n[White").nth(1).map(|g| format!("[White{g}")).unwrap()).unwrap();
        let lib = d.0.join("lib/main.bragd");
        run(&jobs, Work::Import { path: mine, library: lib.clone(), source: "file".into() });
        assert_eq!(count(&lib), 2);
        let zip = d.0.join("sources/custom_3aclub/club.zip");
        let before = std::fs::read(&zip).unwrap();
        let no_rule = jobs.add(Work::Strip { source: "custom:club".into(), dry_run: true });
        while jobs.run_next() {}
        assert!(jobs.list().iter().any(|j| j.id == no_rule && j.status == Status::Failed), "no rule yet");
        let (a, mut o, _) = jobs.sources().into_iter().find(|(a, _, _)| a.id == "custom:club").unwrap();
        o.routes = vec![sources::Route { strip: Some(strong()), library: sources::MAIN.into() }];
        jobs.set_source(&a.id, o).unwrap();
        let dry = run(&jobs, Work::Strip { source: "custom:club".into(), dry_run: true }).report.unwrap();
        assert_eq!((dry.files[0].kept, dry.files[0].stripped), (1, 1));
        assert_eq!(dry.library.as_ref().map(|p| (p.games, p.dry_run)), Some((0, true)), "the weak Game is the user's own too");
        assert_eq!((std::fs::read(&zip).unwrap(), count(&lib)), (before, 2), "a dry run changes nothing");
        let done = run(&jobs, Work::Strip { source: "custom:club".into(), dry_run: false });
        assert_eq!(done.done, 1);
        assert_eq!((games_in(&zip), count(&lib)), (1, 2));
        let pruned = run(&jobs, Work::Prune { library: lib.clone(), dry_run: false }).report.unwrap().library.unwrap();
        assert_eq!(pruned.games, 0, "the file without a rule still wants it");
        // The Source's own weak Game, which nobody else brought, goes.
        let d = crate::tests::Dir::new("strip-job-alone");
        let jobs = club(&d.0, |_| {});
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        let (a, mut o, _) = jobs.sources().into_iter().find(|(a, _, _)| a.id == "custom:club").unwrap();
        o.routes = vec![sources::Route { strip: Some(strong()), library: sources::MAIN.into() }];
        jobs.set_source(&a.id, o).unwrap();
        let pruned = run(&jobs, Work::Prune { library: d.0.join("lib/main.bragd"), dry_run: false }).report.unwrap().library.unwrap();
        assert_eq!((pruned.games, count(&d.0.join("lib/main.bragd"))), (1, 1));
    }

    /// A disk check builds its report once: the container runtime is asked about the images
    /// once, also when the check deleted a Source's oldest downloads.
    #[test]
    fn a_disk_check_builds_its_report_once() {
        let d = crate::tests::Dir::new("once");
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let a = asked.clone();
        let images = Box::new(move || {
            a.fetch_add(1, Ordering::SeqCst);
            vec![("bragd-stockfish:17.1".to_string(), 1000)]
        });
        let jobs = Jobs::open(&d.0, &bragd_core::dirs::app_data().unwrap(), Box::new(Recorded::default()), d.0.join("lib/main.bragd"), vec![], Box::new(|| false), images);
        let url = "https://example.org/club.zip";
        let mut o = sources::find("custom:club", url).unwrap().about().defaults();
        o.url = url.into();
        o.auto = sources::Auto { strip: false, delete_oldest: true, pause: false };
        jobs.set_source("custom:club", o).unwrap();
        let dir = jobs.source_dir("custom:club");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pgn"), [b' '; 20]).unwrap();
        let mut cfg = Config::default();
        cfg.tablebases.path = d.0.join("syzygy").display().to_string();
        jobs.check_disk(&cfg, 1_000_000);
        assert_eq!(asked.load(Ordering::SeqCst), 1, "nothing crossed");
        cfg.disk.items.insert("downloads:custom:club".into(), 10);
        let r = jobs.check_disk(&cfg, 1_000_100);
        assert!(!dir.join("a.pgn").exists(), "the download over the limit went");
        assert!(!r.items.iter().any(|i| i.id == "downloads:custom:club"), "and the report says so: {:?}", r.items);
        assert_eq!(asked.load(Ordering::SeqCst), 2, "once a check");
    }

    #[test]
    fn disk_watch_acts_only_as_allowed() {
        let d = crate::tests::Dir::new("watch");
        let jobs = club(&d.0, |o| {
            o.enabled = true;
            o.routes = vec![sources::Route { strip: Some(strong()), library: sources::MAIN.into() }];
            o.auto = sources::Auto { strip: true, delete_oldest: true, pause: true };
        });
        let dir = jobs.source_dir("custom:club");
        std::fs::create_dir_all(&dir).unwrap();
        for (i, n) in ["old.pgn", "new.pgn"].iter().enumerate() {
            let p = dir.join(n);
            std::fs::write(&p, [b' '; 10]).unwrap();
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64)).unwrap();
        }
        let mut cfg = Config::default();
        cfg.tablebases.path = d.0.join("syzygy").display().to_string();
        cfg.disk.items.insert("downloads:custom:club".into(), 15);
        let r = jobs.check_disk(&cfg, 1_000_000);
        assert!(r.items.iter().any(|i| i.id == "image:bragd-stockfish:17.1" && i.bytes == 1000));
        assert!(!dir.join("old.pgn").exists() && dir.join("new.pgn").exists(), "the oldest download went");
        assert!(jobs.sources().iter().any(|(a, _, m)| a.id == "custom:club" && m.paused));
        assert!(jobs.queue_due(1_000_000, None).is_empty(), "held back");
        assert!(jobs.crossed().iter().any(|c| c.key == "notice.disk_fetch_paused"));
        let strips = || jobs.list().iter().filter(|j| matches!(j.work, Work::Strip { .. })).count();
        assert_eq!(strips(), 1, "its Strip rule is queued");
        // Within the limit again: fetched again, and no second Strip.
        let r = jobs.check_disk(&cfg, 1_000_100);
        assert!(r.crossed.is_empty(), "{:?}", r.crossed);
        assert!(jobs.sources().iter().any(|(a, _, m)| a.id == "custom:club" && !m.paused));
        assert_eq!(jobs.queue_due(1_000_100, None).len(), 1);
        // Crossed again within the day: no second Strip; a day on, one more.
        std::fs::write(dir.join("big.pgn"), [b' '; 20]).unwrap();
        cfg.disk.items.insert("downloads:custom:club".into(), 1);
        jobs.check_disk(&cfg, 1_000_200);
        assert_eq!(strips(), 1);
        std::fs::write(dir.join("big.pgn"), [b' '; 20]).unwrap();
        jobs.check_disk(&cfg, 1_000_000 + 86_400);
        assert_eq!(strips(), 2);
        // Nothing allowed: a notice, and nothing done.
        let d = crate::tests::Dir::new("watch-off");
        let jobs = club(&d.0, |o| o.enabled = true);
        let dir = jobs.source_dir("custom:club");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pgn"), [b' '; 20]).unwrap();
        let r = jobs.check_disk(&cfg, 1_000_000);
        assert_eq!(r.crossed.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["notice.disk_item_over"]);
        assert!(dir.join("a.pgn").exists() && jobs.queue_due(1_000_000, None).len() == 1 && jobs.list().len() == 1);
    }

    /// Every Source has a downloads folder of its own, named by its id, so deleting one Source's
    /// downloads never touches another's.
    #[test]
    fn each_source_has_its_own_downloads_folder() {
        let ids = ["twic", "lichess-db", "custom:club.a", "custom:club_a", "custom:club a", "custom:Club-A", "custom:klubb_ø"];
        let names: Vec<String> = ids.iter().map(|id| folder_name(id)).collect();
        assert_eq!(names[..4], ["twic", "lichess-db", "custom_3aclub_2ea", "custom_3aclub_5fa"]);
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{names:?}");
        assert!(names.iter().all(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')), "{names:?}");
        let d = crate::tests::Dir::new("own-folders");
        let jobs = jobs_in(&d.0, Recorded::default(), Arc::new(AtomicBool::new(false)));
        assert_ne!(jobs.source_dir("custom:club.a"), jobs.source_dir("custom:club_a"));
        assert_eq!(jobs.source_dir("twic"), d.0.join("sources").join("twic"));
    }

    /// A download over its Source's cap is not fetched: the size the server gave waits for the
    /// user's yes, shown as a notice; the yes fetches it that once, and the cap applies again.
    #[test]
    fn a_download_over_its_cap_waits_for_a_yes() {
        let d = crate::tests::Dir::new("too-big");
        let url = "https://example.org/club/games.pgn";
        let net = Recorded { files: [(url.to_string(), PGN.as_bytes().to_vec())].into(), sizes: true, ..Default::default() };
        let jobs = jobs_in(&d.0, net, Arc::default());
        let mut o = sources::find("custom:club", url).unwrap().about().defaults();
        o.url = url.into();
        o.max_download = Some(100);
        jobs.set_source("custom:club", o).unwrap();
        assert!(jobs.allow_download("custom:club").is_err(), "nothing waits for a yes yet");
        let id = jobs.add(Work::Fetch { source: "custom:club".into() });
        while jobs.run_next() {}
        let j = jobs.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!(j.status, Status::Failed);
        let size = PGN.len() as u64;
        assert_eq!(jobs.lock().sources["custom:club"].memo.too_big, Some(size));
        // Its notice says it in words; no raw error line in bytes beside it.
        assert_eq!(jobs.lock().sources["custom:club"].memo.last_error, None);
        assert!(!jobs.source_dir("custom:club").join("games.pgn").exists());
        assert!(!d.0.join("lib/main.bragd").exists(), "nothing imported");
        let notice = jobs.disk_report(&Config::default()).crossed.into_iter().find(|c| c.key == "notice.download_too_big").unwrap();
        assert_eq!(notice.id, "download:too_big:custom:club");
        // Yes: fetched, and the yes is used up.
        let id = jobs.allow_download("custom:club").unwrap();
        while jobs.run_next() {}
        assert_eq!(jobs.list().into_iter().find(|j| j.id == id).unwrap().status, Status::Done);
        assert_eq!(count(&d.0.join("lib/main.bragd")), 2);
        let memo = jobs.lock().sources["custom:club"].memo.clone();
        assert_eq!((memo.too_big, memo.allowed), (None, None));
        assert!(!jobs.disk_report(&Config::default()).crossed.iter().any(|c| c.key == "notice.download_too_big"));
        // Without an answer of its own a Source takes the default cap.
        assert_eq!(sources::cap(&sources::Twic.about().defaults(), &Memo::default()), sources::MAX_DOWNLOAD);
        assert_eq!(sources::MAX_DOWNLOAD, 2_000_000_000);
    }

    /// A Route of RATED: `strip` the minimum rating it keeps (none: every Game), into `library`.
    fn route(min: Option<u16>, library: &str) -> sources::Route {
        sources::Route { strip: min.map(|m| StripRule { min_rating: Some(m), ..Default::default() }), library: library.into() }
    }

    /// One download, read once, fans out: a Game lands in every Library whose Route keeps it,
    /// and a Game no Route keeps is stored nowhere. Each Library prunes by its own Route.
    #[test]
    fn routes_send_each_game_to_every_library_that_keeps_it() {
        let d = crate::tests::Dir::new("routes");
        // Strong Games (2000+) into `main`; anything 1000+ into `club`; 3000+ into `top`.
        let jobs = club(&d.0, |o| o.routes = vec![route(Some(2000), "main"), route(Some(1000), "club"), route(Some(3000), "top")]);
        run(&jobs, Work::Fetch { source: "custom:club".into() });
        let main = d.0.join("lib/main.bragd");
        let (club_lib, top) = (jobs.library_of("club"), jobs.library_of("top"));
        assert_eq!(club_lib, d.0.join("lib/club.bragd"));
        assert_eq!((count(&main), count(&club_lib), count(&top)), (1, 2, 0));
        // The strong Game is in two Libraries; the weak one only in `club`.
        let white = |lib: &Path| -> Vec<String> {
            let l = Library::open(lib).unwrap();
            (1..=l.count().unwrap() as i64).map(|id| l.headers(id).unwrap()["White"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(white(&main), ["Strong"]);
        assert_eq!(white(&club_lib), ["Strong", "Weak"]);
        // No Route keeps anything: nothing is stored anywhere.
        let d2 = crate::tests::Dir::new("routes-none");
        let jobs2 = club(&d2.0, |o| o.routes = vec![route(Some(3000), "main")]);
        run(&jobs2, Work::Fetch { source: "custom:club".into() });
        assert_eq!(count(&d2.0.join("lib/main.bragd")), 0);
        // `club`'s rule raised to 2000: pruning `club` takes the weak Game, `main` is untouched.
        let (a, mut o, _) = jobs.sources().into_iter().find(|(a, _, _)| a.id == "custom:club").unwrap();
        o.routes[1] = route(Some(2000), "club");
        jobs.set_source(&a.id, o).unwrap();
        let pruned = run(&jobs, Work::Prune { library: club_lib.clone(), dry_run: false }).report.unwrap().library.unwrap();
        assert_eq!((pruned.games, count(&club_lib), count(&main)), (1, 1, 1));
        // Routes must name Libraries, each once.
        let (a, mut o, _) = jobs.sources().into_iter().find(|(a, _, _)| a.id == "custom:club").unwrap();
        for bad in [vec![], vec![route(None, "main"), route(Some(1), "main")], vec![route(None, "../x")], vec![route(None, "")]] {
            o.routes = bad.clone();
            assert!(jobs.set_source(&a.id, o.clone()).is_err(), "{bad:?}");
        }
    }
}
