//! A Club file: one SQLite file (`*.bragd-club`) with the Club's name, its rating system, its
//! members with their roles, IDs and club ratings, and the audit log of every rating change.
//! Copying the file shares the Club.
//!
//! A lock stops two directors working on it at once: `<file>.lock` beside it names who has it
//! open, and on which machine. It is a file of its own, so a copy of the Club carries no lock.
//! Someone else's lock opens the Club read-only; *Take over* replaces it, and the audit log says
//! so. A lock of the same user on the same machine is this user's own, left by a window that
//! closed without letting go.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use bragd_core::t;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::rating::{self, Game, Rating, System};
use crate::league::League;
use crate::tournament::{self, Tournament};

/// How many audit log entries one page holds.
pub const LOG_PAGE: usize = 100;

/// A Club file's extension.
pub const EXT: &str = "bragd-club";
/// A Club file's format (`PRAGMA user_version`). Its lock file and the Tournaments and Leagues
/// it keeps as JSON are part of it.
pub const FORMAT: bragd_core::format::Sqlite = bragd_core::format::Sqlite { file: "*.bragd-club", first: 1, schema: SCHEMA, migrations: &[] };

/// A member's role in the Club.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Director,
    Arbiter,
    Member,
}

impl Role {
    fn id(self) -> &'static str {
        match self {
            Role::Director => "director",
            Role::Arbiter => "arbiter",
            Role::Member => "member",
        }
    }

    fn of(s: &str) -> Role {
        match s {
            "director" => Role::Director,
            "arbiter" => Role::Arbiter,
            _ => Role::Member,
        }
    }
}

/// What a director enters for a member.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub name: String,
    pub role: Option<Role>,
    /// The FIDE ID: digits.
    pub fide_id: String,
    /// The national federation's ID, and the federation's three-letter code (`DEN`).
    pub national_id: String,
    pub federation: String,
    /// The Lichess username.
    pub lichess: String,
}

/// A member as the Club page shows them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub role: Role,
    pub fide_id: String,
    pub national_id: String,
    pub federation: String,
    pub lichess: String,
    pub rating: Rating,
}

/// An entry of the audit log: who, when, the old value, the new value and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix time.
    pub at: u64,
    pub who: String,
    /// The member it concerns, by name as it was then; empty for the Club itself. In a
    /// Tournament's log: the player or the board.
    pub member: String,
    /// `rating`, `system` or `lock`; in a Tournament's log `pairing`, `result` or `status`.
    pub what: String,
    pub old: String,
    pub new: String,
    pub why: String,
}

/// Who holds a Club's lock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub user: String,
    pub host: String,
    /// Unix time it was taken.
    pub since: u64,
    /// The Bragd process that holds it: two of one user's processes are two holders.
    #[serde(default)]
    pub pid: u32,
}

impl Holder {
    /// This user on this machine, now.
    pub fn me() -> Holder {
        Holder { user: user(), host: host().to_string(), since: bragd_core::fs::now(), pid: std::process::id() }
    }

    fn same(&self, other: &Holder) -> bool {
        self.user == other.user && self.host == other.host && self.pid == other.pid
    }

    /// A lock this machine's process left behind when it ended without letting go.
    fn stale(&self, me: &Holder) -> bool {
        // pid 0: written before locks named their process.
        self.user == me.user && self.host == me.host && (self.pid == 0 || !running(self.pid))
    }
}

/// Process `pid` is running on this machine.
#[cfg(unix)]
fn running(pid: u32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists; nothing is sent.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}

/// shortcut: without a cheap process check here, a crashed process's lock is taken over by
/// hand; check with OpenProcess when a Windows user reports it.
#[cfg(not(unix))]
fn running(_pid: u32) -> bool {
    true
}

fn user() -> String {
    std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default()
}

/// The machine's name, asked once.
fn host() -> &'static str {
    static HOST: OnceLock<String> = OnceLock::new();
    HOST.get_or_init(|| {
        #[cfg(unix)]
        {
            let mut buf = [0u8; 256];
            // SAFETY: gethostname writes at most `buf.len()` bytes into `buf`.
            if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
                let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                return String::from_utf8_lossy(&buf[..end]).into_owned();
            }
            String::new()
        }
        #[cfg(not(unix))]
        std::env::var("COMPUTERNAME").unwrap_or_default()
    })
}

/// Why a change was refused.
#[derive(Debug, PartialEq)]
pub enum Error {
    /// Someone else has the Club open.
    ReadOnly(Holder),
    /// Only a director may do this.
    NotDirector,
    /// The Club would have no director left.
    LastDirector,
    /// A field is not valid: its text key.
    Invalid(&'static str),
    /// The file was written by a newer Bragd.
    Newer,
    Exists,
    NoMember,
    Db(String),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self {
            Error::ReadOnly(h) => t!("clubs.error.read_only", "user" => h.user, "host" => h.host),
            Error::NotDirector => t!("clubs.error.not_director"),
            Error::LastDirector => t!("clubs.error.last_director"),
            Error::Invalid(key) => t!(key),
            Error::Newer => t!("clubs.error.newer"),
            Error::Exists => t!("clubs.error.exists"),
            Error::NoMember => t!("clubs.error.no_member"),
            Error::Db(e) | Error::Io(e) => e.clone(),
        };
        f.write_str(&s)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        Error::Db(e.to_string())
    }
}

impl From<bragd_core::format::Error> for Error {
    fn from(e: bragd_core::format::Error) -> Error {
        match e {
            bragd_core::format::Error::Newer { .. } => Error::Newer,
            e => Error::Db(e.to_string()),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The lock file of the Club at `path`.
pub fn lock_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

fn read_lock(path: &Path) -> Option<Holder> {
    serde_json::from_slice(&std::fs::read(lock_path(path)).ok()?).ok()
}

fn write_lock(path: &Path, h: &Holder) -> Result<()> {
    bragd_core::fs::replace(&lock_path(path), &serde_json::to_vec(h).map_err(|e| Error::Io(e.to_string()))?, false)?;
    Ok(())
}

/// Takes the lock of the Club at `path`, unless someone else holds it: then that holder.
/// Gives up with the lock file's error when it can be neither read nor removed.
fn take_lock(path: &Path, me: &Holder) -> Result<Option<Holder>> {
    use std::io::Write;
    let mut failed = None;
    for _ in 0..20 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(lock_path(path)) {
            Ok(mut f) => {
                f.write_all(&serde_json::to_vec(me).map_err(|e| Error::Io(e.to_string()))?)?;
                return Ok(None);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match read_lock(path) {
                Some(h) if !h.same(me) && !h.stale(me) => return Ok(Some(h)),
                Some(_) => {
                    write_lock(path, me)?;
                    return Ok(None);
                }
                // Being written this very moment, or unreadable: one that cannot be read is
                // nobody's, and goes.
                None => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    if read_lock(path).is_none() {
                        failed = std::fs::remove_file(lock_path(path)).err();
                    }
                }
            },
            Err(e) => return Err(e.into()),
        }
    }
    let why = failed.map_or_else(|| "?".to_string(), |e| e.to_string());
    Err(Error::Io(format!("{}: {why}", lock_path(path).display())))
}

/// A Club file, open.
pub struct Club {
    path: PathBuf,
    db: Connection,
    me: Holder,
    /// Someone else's lock: the Club is read-only.
    held_by: Option<Holder>,
    /// The Tournaments and Leagues as listed, read once each and again only when changed.
    listed: RefCell<Listing>,
}

/// What `Club::view` lists, by id, as of the file's `data_version`: another process's change
/// to the file empties it, and this one's own change takes out what it changed.
#[derive(Default)]
struct Listing {
    version: Option<i64>,
    tournaments: HashMap<i64, Listed>,
    leagues: HashMap<i64, LeagueListed>,
}

/// A Club as its page shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub path: PathBuf,
    pub name: String,
    pub system: System,
    /// Someone else has it open: it is read-only until taken over.
    pub held_by: Option<Holder>,
    pub members: Vec<Member>,
    /// The newest `LOG_PAGE` entries, newest first; `Club::log` gives the rest.
    pub log: Vec<Entry>,
    /// How many entries the log has in all.
    pub log_total: usize,
    pub tournaments: Vec<Listed>,
    pub leagues: Vec<LeagueListed>,
}

/// A League as the Club's list shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeagueListed {
    pub id: i64,
    /// Why it cannot be opened, when its stored copy is damaged; it can only be deleted.
    pub damaged: Option<String>,
    pub name: String,
    pub date: String,
    pub teams: u32,
    pub rounds: u32,
    /// Rounds paired so far.
    pub paired: u32,
}

/// A Tournament as the Club's list shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed {
    pub id: i64,
    /// Why it cannot be opened, when its stored copy is damaged; it can only be deleted.
    pub damaged: Option<String>,
    pub name: String,
    pub date: String,
    pub system: tournament::System,
    /// The system's name, in the user's language.
    pub system_name: String,
    pub rounds: u32,
    /// Rounds paired so far.
    pub paired: u32,
    pub players: u32,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS club (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS members (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL,
    fide_id TEXT NOT NULL DEFAULT '',
    national_id TEXT NOT NULL DEFAULT '',
    federation TEXT NOT NULL DEFAULT '',
    lichess TEXT NOT NULL DEFAULT '',
    rating REAL NOT NULL,
    deviation REAL NOT NULL,
    volatility REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS log (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    who TEXT NOT NULL,
    member TEXT NOT NULL,
    what TEXT NOT NULL,
    old TEXT NOT NULL,
    new TEXT NOT NULL,
    why TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tournaments (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS leagues (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
";

fn valid(d: &Details) -> Result<()> {
    let ok = |s: &str, max: usize, f: fn(char) -> bool| s.chars().count() <= max && s.chars().all(f);
    if !tournament::name_ok(&d.name) {
        return Err(Error::Invalid("clubs.error.name"));
    }
    if !ok(&d.fide_id, 12, |c| c.is_ascii_digit()) {
        return Err(Error::Invalid("clubs.error.fide_id"));
    }
    if !ok(&d.national_id, 20, |c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(Error::Invalid("clubs.error.national_id"));
    }
    if !(d.federation.is_empty() || d.federation.len() == 3 && d.federation.chars().all(|c| c.is_ascii_uppercase())) {
        return Err(Error::Invalid("clubs.error.federation"));
    }
    // Lichess usernames: 2 to 30 letters, digits, `_` and `-`.
    if !(d.lichess.is_empty() || d.lichess.len() >= 2 && ok(&d.lichess, 30, |c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))) {
        return Err(Error::Invalid("clubs.error.lichess"));
    }
    Ok(())
}

fn round(x: f64) -> String {
    format!("{x:.0}")
}

impl Club {
    /// A new Club at `path`, with `director` its first member and director. The file must not
    /// exist yet.
    pub fn create(path: &Path, name: &str, system: System, director: &str) -> Result<Club> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("clubs.error.name"));
        }
        valid(&Details { name: director.into(), ..Details::default() })?;
        if path.exists() {
            return Err(Error::Exists);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let me = Holder::me();
        // A stale lock beside a file that is gone is nobody's.
        let _ = std::fs::remove_file(lock_path(path));
        take_lock(path, &me)?;
        let mut db = Connection::open(path)?;
        FORMAT.open(&mut db)?;
        db.execute("INSERT INTO club (key, value) VALUES ('name', ?1), ('system', ?2)", params![name.trim(), system_id(system)])?;
        let club = Club { path: path.into(), db, me, held_by: None, listed: RefCell::default() };
        club.insert(&Details { name: director.trim().into(), role: Some(Role::Director), ..Details::default() }, Rating::default())?;
        Ok(club)
    }

    /// The Club at `path`: for editing when its lock is free or this user's own, otherwise
    /// read-only, naming who has it.
    pub fn open(path: &Path) -> Result<Club> {
        if !path.is_file() {
            return Err(Error::Io(t!("clubs.error.missing", "path" => path.display())));
        }
        let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let version = FORMAT.check(&db)?;
        let me = Holder::me();
        let held_by = take_lock(path, &me)?;
        match &held_by {
            None => FORMAT.open(&mut db)?,
            // Brought up to date only by whoever has it open; until then it cannot be read.
            Some(h) if version < FORMAT.version() => return Err(Error::ReadOnly(h.clone())),
            Some(_) => {}
        }
        Ok(Club { path: path.into(), db, me, held_by, listed: RefCell::default() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn read_only(&self) -> bool {
        self.held_by.is_some()
    }

    fn value(&self, key: &str) -> Result<String> {
        Ok(self.db.query_row("SELECT value FROM club WHERE key = ?1", [key], |r| r.get(0)).optional()?.unwrap_or_default())
    }

    pub fn name(&self) -> Result<String> {
        self.value("name")
    }

    pub fn system(&self) -> Result<System> {
        Ok(if self.value("system")? == "elo" { System::Elo } else { System::Glicko2 })
    }

    pub fn members(&self) -> Result<Vec<Member>> {
        let mut q = self.db.prepare("SELECT id, name, role, fide_id, national_id, federation, lichess, rating, deviation, volatility FROM members ORDER BY name COLLATE NOCASE, id")?;
        let rows = q.query_map([], |r| {
            Ok(Member {
                id: r.get(0)?,
                name: r.get(1)?,
                role: Role::of(&r.get::<_, String>(2)?),
                fide_id: r.get(3)?,
                national_id: r.get(4)?,
                federation: r.get(5)?,
                lichess: r.get(6)?,
                rating: Rating { rating: r.get(7)?, deviation: r.get(8)?, volatility: r.get(9)? },
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn member(&self, id: i64) -> Result<Member> {
        self.members()?.into_iter().find(|m| m.id == id).ok_or(Error::NoMember)
    }

    /// The audit log, newest first.
    /// A page of the audit log, newest first, after the newest `skip` entries.
    pub fn log(&self, skip: usize) -> Result<Vec<Entry>> {
        let mut q = self.db.prepare("SELECT at, who, member, what, old, new, why FROM log ORDER BY id DESC LIMIT ?1 OFFSET ?2")?;
        let rows = q.query_map([LOG_PAGE as i64, skip as i64], |r| Ok(Entry { at: r.get::<_, i64>(0)? as u64, who: r.get(1)?, member: r.get(2)?, what: r.get(3)?, old: r.get(4)?, new: r.get(5)?, why: r.get(6)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn view(&self) -> Result<View> {
        Ok(View { path: self.path.clone(), name: self.name()?, system: self.system()?, held_by: self.held_by.clone(), members: self.members()?, log: self.log(0)?, log_total: self.db.query_row("SELECT count(*) FROM log", [], |r| r.get::<_, i64>(0))? as usize, tournaments: self.tournaments()?, leagues: self.leagues()? })
    }

    /// Empties the listing when another process changed the file since it was made.
    fn listing(&self) -> Result<std::cell::RefMut<'_, Listing>> {
        let version: i64 = self.db.query_row("PRAGMA data_version", [], |r| r.get(0))?;
        let mut l = self.listed.borrow_mut();
        if l.version != Some(version) {
            *l = Listing { version: Some(version), ..Listing::default() };
        }
        Ok(l)
    }

    /// Tournament or League `id` is to be read again for the listing.
    fn changed(&self, id: i64) {
        let mut l = self.listed.borrow_mut();
        l.tournaments.remove(&id);
        l.leagues.remove(&id);
    }

    /// The ids of `table`, newest first, with the stored data of those `known` does not hold.
    fn unlisted(&self, table: &str, known: impl Fn(i64) -> bool) -> Result<Vec<(i64, Option<String>)>> {
        let ids: Vec<i64> = self.db.prepare(&format!("SELECT id FROM {table} ORDER BY id DESC"))?.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        let mut q = self.db.prepare(&format!("SELECT data FROM {table} WHERE id = ?1"))?;
        ids.into_iter().map(|id| Ok((id, if known(id) { None } else { Some(q.query_row([id], |r| r.get(0))?) }))).collect()
    }

    /// The Club's Tournaments, newest first.
    pub fn tournaments(&self) -> Result<Vec<Listed>> {
        let mut l = self.listing()?;
        let rows = self.unlisted("tournaments", |id| l.tournaments.contains_key(&id))?;
        let mut out = vec![];
        for (id, data) in rows {
            if let Some(data) = data {
                // One damaged Tournament must not keep the rest of the Club out of reach.
                let listed = match parse(&data) {
                    Ok(t) => Listed { id, damaged: None, name: t.name, date: t.date, system: t.system, system_name: String::new(), rounds: t.rounds, paired: t.played.len() as u32, players: t.players.len() as u32 },
                    Err(e) => Listed { id, damaged: Some(e.to_string()), name: damaged_name(&data), date: String::new(), system: tournament::System::Knockout, system_name: String::new(), rounds: 0, paired: 0, players: 0 },
                };
                l.tournaments.insert(id, listed);
            }
            let t = &l.tournaments[&id];
            // Named in the language of the moment, which may have changed since it was read.
            let system_name = if t.damaged.is_none() { bragd_core::t!(t.system.key()) } else { String::new() };
            out.push(Listed { system_name, ..t.clone() });
        }
        Ok(out)
    }

    pub fn tournament(&self, id: i64) -> Result<Tournament> {
        let data: String = self.db.query_row("SELECT data FROM tournaments WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or(Error::Invalid("tournaments.error.missing"))?;
        parse(&data)
    }

    /// Adds a Tournament, by a director or an arbiter; its id.
    pub fn add_tournament(&self, by: i64, t: &Tournament) -> Result<i64> {
        let who = self.official(by)?;
        let mut t = t.clone();
        if t.arbiter.is_empty() {
            t.arbiter = who;
        }
        self.db.execute("INSERT INTO tournaments (data) VALUES (?1)", [json(&t)?])?;
        let id = self.db.last_insert_rowid();
        self.changed(id);
        Ok(id)
    }

    /// Adds a Tournament read from a bundle, which may come from another Club: its players'
    /// member numbers are that Club's, so each is linked again to the member here with the same
    /// FIDE ID, or to none, and it has not been rated here. Its id.
    pub fn import_tournament(&self, by: i64, t: &Tournament) -> Result<i64> {
        let members = self.members()?;
        let mut t = t.clone();
        t.rated = false;
        for i in 0..t.players.len() {
            let fide = &t.players[i].fide_id;
            let mut same = members.iter().filter(|m| !fide.is_empty() && m.fide_id == *fide);
            let member = match (same.next(), same.next()) {
                (Some(m), None) if !t.players[..i].iter().any(|p| p.member == Some(m.id)) => Some(m.id),
                _ => None,
            };
            t.players[i].member = member;
        }
        self.add_tournament(by, &t)
    }

    /// Runs `f` on Tournament `id` as the director or arbiter `by`, whose name it is given for
    /// the log, and keeps what it changed. Nothing is kept when `f` fails.
    pub fn change_tournament<R>(&self, by: i64, id: i64, f: impl FnOnce(&mut Tournament, &str) -> Result<R>) -> Result<R> {
        self.write(|| {
            let who = self.official(by)?;
            let mut t = self.tournament(id)?;
            let r = f(&mut t, &who)?;
            self.changed(id);
            self.db.execute("UPDATE tournaments SET data = ?2 WHERE id = ?1", params![id, json(&t)?])?;
            Ok(r)
        })
    }

    /// Runs `f` as one write that no other process can interleave with, once the lock is
    /// seen to be still this process's inside it.
    fn write<R>(&self, f: impl FnOnce() -> Result<R>) -> Result<R> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        self.director_free()?;
        let r = f()?;
        tx.commit()?;
        Ok(r)
    }

    /// Rates the members from the games they played each other in Tournament `id`, as one
    /// rating period, once, when every Round is played; the audit log names the Tournament.
    pub fn rate_tournament(&self, by: i64, id: i64) -> Result<()> {
        self.write(|| {
            let who = self.director(by)?;
            let mut t = self.tournament(id)?;
            if t.rated {
                return Err(Error::Invalid("tournaments.error.rated"));
            }
            // Rated once and for good, so only when no Round is left to play.
            if !t.over() {
                return Err(Error::Invalid("tournaments.error.not_over"));
            }
            self.rate_period(&who, &t.member_games(), &t.name)?;
            t.rated = true;
            self.changed(id);
            self.db.execute("UPDATE tournaments SET data = ?2 WHERE id = ?1", params![id, json(&t)?])?;
            Ok(())
        })
    }

    /// Brings Tournament `id`, run online, home from the Bragd server's record `remote`: its
    /// players, Rounds and log as the server has them. Each Game between members of this Club
    /// that ended since the last time rates them at once, as a rating period, logged under the
    /// Tournament's name; once every Round is played it counts as rated. How many Games were
    /// rated.
    pub fn bring_home(&self, by: i64, id: i64, remote: &Tournament) -> Result<usize> {
        self.write(|| {
            let who = self.director(by)?;
            let t = self.tournament(id)?;
            if t.online.is_empty() {
                return Err(Error::Invalid("tournaments.error.not_online"));
            }
            let members: std::collections::HashSet<i64> = self.members()?.iter().map(|m| m.id).collect();
            let member = |p: usize| remote.players.get(p).and_then(|p| p.member).filter(|m| members.contains(m));
            let mut games = vec![];
            for (r, round) in remote.played.iter().enumerate() {
                for (b, g) in round.games.iter().enumerate() {
                    let Some(o) = g.result.filter(|o| o.played()) else { continue };
                    let here = t.played.get(r).and_then(|x| x.games.get(b));
                    if here.is_some_and(|h| h.result.is_some() && (h.white, h.black) == (g.white, g.black)) {
                        continue;
                    }
                    if let (Some(w), Some(k)) = (member(g.white), member(g.black)) {
                        games.push((w, k, o.points().0 as f64 / 2.0));
                    }
                }
            }
            if !games.is_empty() {
                self.rate_period(&who, &games, &t.name)?;
            }
            let home = Tournament { online: t.online.clone(), rated: remote.over(), ..remote.clone() };
            self.changed(id);
            self.db.execute("UPDATE tournaments SET data = ?2 WHERE id = ?1", params![id, json(&home)?])?;
            Ok(games.len())
        })
    }

    /// A director replaces the last Round's pairing of Tournament `id` by hand, with a reason;
    /// the warnings it was kept with.
    pub fn set_pairing(&self, by: i64, id: i64, pairs: &[(usize, usize)], bye: Option<usize>, why: &str) -> Result<Vec<tournament::Warning>> {
        self.director(by)?;
        self.change_tournament(by, id, |t, who| t.set_pairing(who, pairs, bye, why))
    }

    /// Deletes a Tournament; only a director may.
    /// The Club's Leagues, newest first.
    pub fn leagues(&self) -> Result<Vec<LeagueListed>> {
        let mut l = self.listing()?;
        let rows = self.unlisted("leagues", |id| l.leagues.contains_key(&id))?;
        let mut out = vec![];
        for (id, data) in rows {
            if let Some(data) = data {
                let listed = match parse_league(&data) {
                    Ok(x) => LeagueListed { id, damaged: None, rounds: x.rounds(), name: x.name, date: x.date, teams: x.teams.len() as u32, paired: x.played.len() as u32 },
                    Err(e) => LeagueListed { id, damaged: Some(e.to_string()), name: damaged_name(&data), date: String::new(), rounds: 0, teams: 0, paired: 0 },
                };
                l.leagues.insert(id, listed);
            }
            out.push(l.leagues[&id].clone());
        }
        Ok(out)
    }

    pub fn league(&self, id: i64) -> Result<League> {
        let data: String = self.db.query_row("SELECT data FROM leagues WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or(Error::Invalid("leagues.error.missing"))?;
        parse_league(&data)
    }

    /// A new League, set up by a director or an arbiter.
    pub fn add_league(&self, by: i64, l: &League) -> Result<i64> {
        self.official(by)?;
        self.db.execute("INSERT INTO leagues (data) VALUES (?1)", [json(l)?])?;
        let id = self.db.last_insert_rowid();
        self.changed(id);
        Ok(id)
    }

    /// Changes a League as `f` says, by a director or an arbiter (named to `f` for the log);
    /// nothing is kept when `f` fails.
    pub fn change_league<R>(&self, by: i64, id: i64, f: impl FnOnce(&mut League, &str) -> Result<R>) -> Result<R> {
        self.write(|| {
            let who = self.official(by)?;
            let mut l = self.league(id)?;
            let r = f(&mut l, &who)?;
            self.changed(id);
            self.db.execute("UPDATE leagues SET data = ?2 WHERE id = ?1", params![id, json(&l)?])?;
            Ok(r)
        })
    }

    pub fn remove_league(&self, by: i64, id: i64) -> Result<()> {
        self.director(by)?;
        self.changed(id);
        self.db.execute("DELETE FROM leagues WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn remove_tournament(&self, by: i64, id: i64) -> Result<()> {
        self.director(by)?;
        self.changed(id);
        self.db.execute("DELETE FROM tournaments WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Like `director`, but an arbiter may also run a Tournament.
    fn official(&self, by: i64) -> Result<String> {
        match self.director(by) {
            Err(Error::NotDirector) => match self.member(by) {
                Ok(m) if m.role == Role::Arbiter => self.director_free().map(|_| m.name),
                _ => Err(Error::NotDirector),
            },
            r => r,
        }
    }

    /// Checks that the Club is not someone else's to change.
    fn director_free(&self) -> Result<()> {
        if let Some(h) = &self.held_by {
            return Err(Error::ReadOnly(h.clone()));
        }
        if let Some(h) = read_lock(&self.path).filter(|h| !h.same(&self.me)) {
            return Err(Error::ReadOnly(h));
        }
        Ok(())
    }

    /// Checks that the Club may be changed, by the member `by` acting as a director; their name.
    fn director(&self, by: i64) -> Result<String> {
        // The lock may have been taken over since this window opened the Club.
        self.director_free()?;
        let m = self.member(by).map_err(|_| Error::NotDirector)?;
        if m.role != Role::Director {
            return Err(Error::NotDirector);
        }
        Ok(m.name)
    }

    fn insert(&self, d: &Details, r: Rating) -> Result<i64> {
        self.db.execute(
            "INSERT INTO members (name, role, fide_id, national_id, federation, lichess, rating, deviation, volatility) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![d.name.trim(), d.role.unwrap_or(Role::Member).id(), d.fide_id, d.national_id, d.federation, d.lichess, r.rating, r.deviation, r.volatility],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    fn write_log(&self, who: &str, member: &str, what: &str, old: &str, new: &str, why: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO log (at, who, member, what, old, new, why) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![bragd_core::fs::now() as i64, who, member, what, old, new, why],
        )?;
        Ok(())
    }

    /// A new member, starting at `rating` (a rating list's, say) or the system's default.
    pub fn add(&self, by: i64, d: &Details, rating: Option<f64>) -> Result<i64> {
        self.director(by)?;
        valid(d)?;
        let mut r = Rating::default();
        if let Some(x) = rating {
            check_rating(x)?;
            r.rating = x;
        }
        self.insert(d, r)
    }

    /// A member's name, role and IDs.
    pub fn update(&self, by: i64, id: i64, d: &Details) -> Result<()> {
        self.director(by)?;
        valid(d)?;
        let m = self.member(id)?;
        let role = d.role.unwrap_or(m.role);
        if m.role == Role::Director && role != Role::Director && self.directors()? == 1 {
            return Err(Error::LastDirector);
        }
        self.db.execute(
            "UPDATE members SET name = ?2, role = ?3, fide_id = ?4, national_id = ?5, federation = ?6, lichess = ?7 WHERE id = ?1",
            params![id, d.name.trim(), role.id(), d.fide_id, d.national_id, d.federation, d.lichess],
        )?;
        Ok(())
    }

    pub fn remove(&self, by: i64, id: i64) -> Result<()> {
        self.director(by)?;
        if self.member(id)?.role == Role::Director && self.directors()? == 1 {
            return Err(Error::LastDirector);
        }
        self.db.execute("DELETE FROM members WHERE id = ?1", [id])?;
        Ok(())
    }

    fn directors(&self) -> Result<i64> {
        Ok(self.db.query_row("SELECT count(*) FROM members WHERE role = 'director'", [], |r| r.get(0))?)
    }

    /// A director sets a member's rating by hand, saying why; the audit log keeps it.
    pub fn set_rating(&self, by: i64, id: i64, rating: f64, why: &str) -> Result<()> {
        let who = self.director(by)?;
        check_rating(rating)?;
        if why.trim().is_empty() {
            return Err(Error::Invalid("clubs.error.why"));
        }
        let m = self.member(id)?;
        let tx = self.db.unchecked_transaction()?;
        self.db.execute("UPDATE members SET rating = ?2 WHERE id = ?1", params![id, rating])?;
        self.write_log(&who, &m.name, "rating", &round(m.rating.rating), &round(rating), why.trim())?;
        tx.commit()?;
        Ok(())
    }

    /// A director changes how the Club rates; the ratings stay as they are.
    pub fn set_system(&self, by: i64, system: System, why: &str) -> Result<()> {
        let who = self.director(by)?;
        let old = self.system()?;
        if old == system {
            return Ok(());
        }
        let tx = self.db.unchecked_transaction()?;
        self.db.execute("UPDATE club SET value = ?1 WHERE key = 'system'", [system_id(system)])?;
        self.write_log(&who, "", "system", system_id(old), system_id(system), why.trim())?;
        tx.commit()?;
        Ok(())
    }

    /// One rating period: each game is (white, black, white's score), every rating worked out
    /// from the ratings before the period. Logged as `who` did it, for `why` (a Tournament).
    pub fn rate(&self, by: i64, games: &[(i64, i64, f64)], why: &str) -> Result<()> {
        let who = self.director(by)?;
        let tx = self.db.unchecked_transaction()?;
        self.rate_period(&who, games, why)?;
        tx.commit()?;
        Ok(())
    }

    /// `rate` inside a transaction the caller holds.
    fn rate_period(&self, who: &str, games: &[(i64, i64, f64)], why: &str) -> Result<()> {
        let system = self.system()?;
        let before: std::collections::HashMap<i64, Member> = self.members()?.into_iter().map(|m| (m.id, m)).collect();
        let mut played: std::collections::BTreeMap<i64, Vec<Game>> = std::collections::BTreeMap::new();
        for &(w, b, s) in games {
            let (Some(mw), Some(mb)) = (before.get(&w), before.get(&b)) else { return Err(Error::NoMember) };
            if !(0.0..=1.0).contains(&s) || w == b {
                return Err(Error::Invalid("clubs.error.result"));
            }
            played.entry(w).or_default().push(Game { opponent: mb.rating, score: s });
            played.entry(b).or_default().push(Game { opponent: mw.rating, score: 1.0 - s });
        }
        for (id, gs) in &played {
            let m = &before[id];
            let r = rating::rate(system, m.rating, gs);
            self.db.execute("UPDATE members SET rating = ?2, deviation = ?3, volatility = ?4 WHERE id = ?1", params![id, r.rating, r.deviation, r.volatility])?;
            self.write_log(who, &m.name, "rating", &round(m.rating.rating), &round(r.rating), why)?;
        }
        // Glicko-2's step 6: a member who did not play is known less well; the rating stays.
        if system == System::Glicko2 {
            for m in before.values().filter(|m| !played.contains_key(&m.id)) {
                let deviation = rating::glicko2(m.rating, &[]).deviation.min(Rating::default().deviation);
                self.db.execute("UPDATE members SET deviation = ?2 WHERE id = ?1", params![m.id, deviation])?;
            }
        }
        Ok(())
    }

    /// Takes the lock from whoever holds it, the member `by` (a director) saying so in the
    /// audit log. Then the Club can be changed here.
    pub fn take_over(&mut self, by: i64) -> Result<()> {
        let Some(old) = read_lock(&self.path).filter(|h| !h.same(&self.me)).or_else(|| self.held_by.clone()) else {
            return Ok(());
        };
        let m = self.member(by).map_err(|_| Error::NotDirector)?;
        if m.role != Role::Director {
            return Err(Error::NotDirector);
        }
        self.me = Holder::me();
        write_lock(&self.path, &self.me)?;
        self.held_by = None;
        self.write_log(&m.name, "", "lock", &format!("{}@{}", old.user, old.host), &format!("{}@{}", self.me.user, self.me.host), &t!("clubs.took_over"))?;
        Ok(())
    }
}

impl Drop for Club {
    /// Lets go of the lock, if it is still this user's.
    fn drop(&mut self) {
        if self.held_by.is_none() && read_lock(&self.path).is_some_and(|h| h.same(&self.me)) {
            let _ = std::fs::remove_file(lock_path(&self.path));
        }
    }
}

// Tournaments and Leagues read from their JSON, for tests that count work.
#[cfg(test)]
thread_local! { static PARSED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

fn parse(data: &str) -> Result<Tournament> {
    #[cfg(test)]
    PARSED.set(PARSED.get() + 1);
    let t: Tournament = serde_json::from_str(data).map_err(|e| Error::Db(e.to_string()))?;
    // A Club file is shared by copying it: one edited by hand must not crash the page.
    if t.sound() { Ok(t) } else { Err(Error::Invalid("tournaments.error.damaged")) }
}

/// The name a damaged Tournament or League was stored with, if that much of it can be read.
fn damaged_name(data: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(data).unwrap_or_default();
    v["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(100).collect()
}

fn parse_league(data: &str) -> Result<League> {
    #[cfg(test)]
    PARSED.set(PARSED.get() + 1);
    let l: League = serde_json::from_str(data).map_err(|e| Error::Db(e.to_string()))?;
    if l.sound() { Ok(l) } else { Err(Error::Invalid("leagues.error.damaged")) }
}

fn json(t: &impl Serialize) -> Result<String> {
    serde_json::to_string(t).map_err(|e| Error::Db(e.to_string()))
}

fn system_id(s: System) -> &'static str {
    match s {
        System::Glicko2 => "glicko2",
        System::Elo => "elo",
    }
}

fn check_rating(x: f64) -> Result<()> {
    if x.is_finite() && (0.0..=4000.0).contains(&x) { Ok(()) } else { Err(Error::Invalid("clubs.error.rating")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Club file in a folder of its own in the temporary folder, gone when dropped.
    pub struct Tmp(pub PathBuf);

    impl Tmp {
        pub fn new(name: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("bragd-clubs-{name}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }

        fn club(&self) -> PathBuf {
            self.0.join("club.bragd-club")
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn someone_else(path: &Path) {
        write_lock(path, &Holder { user: "anna".into(), host: "club-pc".into(), since: 1, pid: 1 }).unwrap();
    }

    #[test]
    fn a_club_keeps_its_members_roles_and_ids() {
        let d = Tmp::new("members");
        let c = Club::create(&d.club(), "Skakklubben", System::default(), "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let id = c.add(me, &Details { name: "Bo".into(), fide_id: "1401234".into(), national_id: "12345".into(), federation: "DEN".into(), lichess: "bo_k".into(), ..Details::default() }, Some(1820.0)).unwrap();
        drop(c);
        let c = Club::open(&d.club()).unwrap();
        let v = c.view().unwrap();
        assert_eq!((v.name.as_str(), v.system, v.held_by), ("Skakklubben", System::Glicko2, None));
        let bo = v.members.iter().find(|m| m.id == id).unwrap();
        assert_eq!((bo.role, bo.fide_id.as_str(), bo.federation.as_str(), bo.lichess.as_str(), bo.rating.rating), (Role::Member, "1401234", "DEN", "bo_k", 1820.0));
        for bad in [
            Details { name: " ".into(), ..Details::default() },
            Details { name: "X".into(), fide_id: "14a".into(), ..Details::default() },
            Details { name: "X".into(), federation: "den".into(), ..Details::default() },
            Details { name: "X".into(), lichess: "a b".into(), ..Details::default() },
        ] {
            assert!(matches!(c.add(me, &bad, None), Err(Error::Invalid(_))), "{bad:?}");
        }
        c.update(me, id, &Details { name: "Bo K".into(), role: Some(Role::Arbiter), ..Details::default() }).unwrap();
        assert_eq!(c.member(id).unwrap().role, Role::Arbiter);
        // Only a director changes the Club, and it always keeps one.
        assert_eq!(c.add(id, &Details { name: "Y".into(), ..Details::default() }, None), Err(Error::NotDirector));
        assert_eq!(c.remove(me, me), Err(Error::LastDirector));
        assert_eq!(c.update(me, me, &Details { name: "Mette".into(), role: Some(Role::Member), ..Details::default() }), Err(Error::LastDirector));
        c.remove(me, id).unwrap();
        assert_eq!(c.members().unwrap().len(), 1);
        assert_eq!(Club::create(&d.club(), "Again", System::Elo, "X").err(), Some(Error::Exists));
    }

    #[test]
    fn a_rating_edit_is_logged_with_who_when_old_new_and_why() {
        let d = Tmp::new("log");
        let c = Club::create(&d.club(), "K", System::Elo, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, Some(1600.0)).unwrap();
        assert_eq!(c.set_rating(me, bo, 1650.0, "  "), Err(Error::Invalid("clubs.error.why")));
        assert_eq!(c.set_rating(bo, bo, 2000.0, "mine"), Err(Error::NotDirector));
        assert_eq!(c.set_rating(me, bo, f64::NAN, "x"), Err(Error::Invalid("clubs.error.rating")));
        let before = bragd_core::fs::now();
        c.set_rating(me, bo, 1650.0, "Rated games at the open").unwrap();
        let log = c.log(0).unwrap();
        assert_eq!(log.len(), 1);
        let e = &log[0];
        assert_eq!((e.who.as_str(), e.member.as_str(), e.what.as_str(), e.old.as_str(), e.new.as_str(), e.why.as_str()), ("Mette", "Bo", "rating", "1600", "1650", "Rated games at the open"));
        assert!(e.at >= before);
        assert_eq!(c.member(bo).unwrap().rating.rating, 1650.0);
    }

    #[test]
    fn a_rating_period_rates_every_player_from_the_ratings_before_it() {
        let d = Tmp::new("rate");
        let c = Club::create(&d.club(), "K", System::Elo, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, Some(1500.0)).unwrap();
        c.rate(me, &[(me, bo, 1.0), (bo, me, 1.0)], "Club evening").unwrap();
        // One win each between equals: back where they started.
        assert_eq!(c.member(me).unwrap().rating.rating, 1500.0);
        assert_eq!(c.member(bo).unwrap().rating.rating, 1500.0);
        c.rate(me, &[(me, bo, 1.0)], "Club evening").unwrap();
        assert_eq!(c.member(me).unwrap().rating.rating, 1510.0);
        assert_eq!(c.member(bo).unwrap().rating.rating, 1490.0);
        assert_eq!(c.log(0).unwrap().len(), 4);
        assert_eq!(c.rate(me, &[(me, 999, 1.0)], "x"), Err(Error::NoMember));
        c.set_system(me, System::Glicko2, "Move to Glicko-2").unwrap();
        assert_eq!((c.system().unwrap(), c.log(0).unwrap()[0].what.as_str()), (System::Glicko2, "system"));
    }

    #[test]
    fn under_glicko2_a_member_who_did_not_play_is_known_less_well() {
        let d = Tmp::new("step6");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, Some(1500.0)).unwrap();
        let cy = c.add(me, &Details { name: "Cy".into(), ..Details::default() }, Some(1700.0)).unwrap();
        c.db.execute("UPDATE members SET deviation = 50 WHERE id = ?1", [cy]).unwrap();
        c.rate(me, &[(me, bo, 1.0)], "Club evening").unwrap();
        // Step 6: phi* = sqrt(phi^2 + sigma^2), on Glicko-2's scale of 173.7178.
        let phi = 50.0 / 173.7178_f64;
        let want = 173.7178 * (phi * phi + 0.06 * 0.06).sqrt();
        let got = c.member(cy).unwrap().rating;
        assert!((got.deviation - want).abs() < 1e-9 && got.deviation > 51.0, "{got:?}");
        assert_eq!(got.rating, 1700.0);
        // Never less known than a new member.
        c.db.execute("UPDATE members SET deviation = 349.9 WHERE id = ?1", [cy]).unwrap();
        c.rate(me, &[(me, bo, 1.0)], "Club evening").unwrap();
        assert_eq!(c.member(cy).unwrap().rating.deviation, 350.0);
    }

    #[test]
    fn a_lock_that_can_be_neither_read_nor_removed_is_an_error_not_a_hang() {
        let d = Tmp::new("badlock");
        let path = d.club();
        drop(Club::create(&path, "K", System::Glicko2, "Mette").unwrap());
        // A folder where the lock file should be: it cannot be read, and remove_file fails.
        std::fs::create_dir(lock_path(&path)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        std::thread::spawn(move || tx.send(Club::open(&p).err()).unwrap());
        // The limit only guards against the hang this test is about.
        let got = rx.recv_timeout(std::time::Duration::from_secs(30)).expect("take_lock gave up");
        assert!(matches!(got, Some(Error::Io(_))), "{got:?}");
    }

    #[cfg(unix)]
    #[test]
    fn another_process_of_this_user_holds_its_own_lock_and_a_dead_ones_is_free() {
        let d = Tmp::new("pidlock");
        let path = d.club();
        drop(Club::create(&path, "K", System::Glicko2, "Mette").unwrap());
        let me = Holder::me();
        // Process 1 is always running.
        write_lock(&path, &Holder { pid: 1, ..me.clone() }).unwrap();
        let c = Club::open(&path).unwrap();
        assert!(c.read_only(), "another Bragd process of this user has it");
        drop(c);
        assert_eq!(read_lock(&path).map(|h| h.pid), Some(1), "and keeps its lock when this one closes");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let dead = child.id();
        child.wait().unwrap();
        write_lock(&path, &Holder { pid: dead, ..me }).unwrap();
        assert!(!Club::open(&path).unwrap().read_only(), "a lock left by a process that ended is free");
    }

    #[test]
    fn someone_elses_lock_opens_the_club_read_only_until_taken_over() {
        let d = Tmp::new("lock");
        let path = d.club();
        let c = Club::create(&path, "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        assert!(lock_path(&path).exists(), "the open Club is locked");
        // The same user on the same machine: a second window opens it too.
        let c2 = Club::open(&path).unwrap();
        assert!(!c2.read_only());
        drop(c2);
        drop(c);
        assert!(!lock_path(&path).exists(), "closing lets go of the lock");
        someone_else(&path);
        let mut c = Club::open(&path).unwrap();
        let held = c.view().unwrap().held_by.unwrap();
        assert_eq!((held.user.as_str(), held.host.as_str()), ("anna", "club-pc"));
        assert!(matches!(c.set_rating(me, me, 1600.0, "x"), Err(Error::ReadOnly(_))));
        c.take_over(me).unwrap();
        assert!(!c.read_only());
        c.set_rating(me, me, 1600.0, "x").unwrap();
        let log = c.log(0).unwrap();
        assert_eq!((log[1].what.as_str(), log[1].old.as_str(), log[1].who.as_str()), ("lock", "anna@club-pc", "Mette"));
        // Taken over by someone else in turn while open here: no more changes from here.
        someone_else(&path);
        assert!(matches!(c.set_rating(me, me, 1700.0, "x"), Err(Error::ReadOnly(_))));
        drop(c);
        assert!(lock_path(&path).exists(), "another's lock is left alone");
    }

    #[test]
    fn leagues_are_kept_in_the_club_file_and_run_by_directors_and_arbiters() {
        use crate::league::Team;
        let d = Tmp::new("leagues");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let arb = c.add(me, &Details { name: "Arne".into(), role: Some(Role::Arbiter), ..Details::default() }, None).unwrap();
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, None).unwrap();
        let l = League::new("Division 1", 1, false, "2026-11-05").unwrap();
        assert_eq!(c.add_league(bo, &l), Err(Error::NotDirector));
        let id = c.add_league(arb, &l).unwrap();
        c.change_league(arb, id, |l, _| {
            for n in ["K1", "K2"] {
                l.add_team(Team { name: n.into(), players: vec![tournament::Player { name: format!("{n} a"), ..tournament::Player::default() }] })?;
            }
            l.pair_next()
        })
        .unwrap();
        assert!(c.change_league(arb, id, |l, _| l.pair_next()).is_err(), "nothing kept from a failed step");
        c.change_league(arb, id, |l, who| l.set_result(who, 0, 0, 0, Some(tournament::Outcome::White), "")).unwrap();
        assert_eq!(c.remove_league(arb, id), Err(Error::NotDirector));
        drop(c);
        let c = Club::open(&d.club()).unwrap();
        let listed = c.view().unwrap().leagues;
        assert_eq!((listed.len(), listed[0].name.as_str(), listed[0].teams, listed[0].rounds, listed[0].paired), (1, "Division 1", 2, 1, 1));
        assert_eq!(c.league(id).unwrap().standings()[0].match_points, 4);
        c.remove_league(me, id).unwrap();
        assert_eq!(c.league(id), Err(Error::Invalid("leagues.error.missing")));
    }

    #[test]
    fn tournaments_are_kept_in_the_club_file_and_run_by_directors_and_arbiters() {
        use crate::tournament::{self, Status};
        let d = Tmp::new("tournaments");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let arb = c.add(me, &Details { name: "Arne".into(), role: Some(Role::Arbiter), ..Details::default() }, None).unwrap();
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, None).unwrap();
        let t = Tournament::new("Autumn Swiss", tournament::System::Dutch { baku: false }, 5, "2026-11-05").unwrap();
        assert_eq!(c.add_tournament(bo, &t), Err(Error::NotDirector));
        let id = c.add_tournament(arb, &t).unwrap();
        // An arbiter runs the night; nothing is kept when a step fails.
        c.change_tournament(arb, id, |t, _| {
            for n in ["Ann", "Bob"] {
                let p = t.register(tournament::Player { name: n.into(), ..tournament::Player::default() })?;
                t.set_status("", p, Status::Here)?;
            }
            t.pair_next()
        })
        .unwrap();
        assert!(c.change_tournament(arb, id, |t, _| t.pair_next()).is_err());
        assert_eq!(c.change_tournament(arb, id, |t, who| t.set_result(who, 0, 0, Some(tournament::Outcome::Draw), "").map(|_| who.to_string())).unwrap(), "Arne");
        assert_eq!(c.remove_tournament(arb, id), Err(Error::NotDirector));
        assert_eq!(c.set_pairing(arb, id, &[(1, 0)], None, "x"), Err(Error::NotDirector));
        drop(c);
        let c = Club::open(&d.club()).unwrap();
        let listed = c.view().unwrap().tournaments;
        assert_eq!((listed.len(), listed[0].name.as_str(), listed[0].paired, listed[0].players), (1, "Autumn Swiss", 1, 2));
        assert_eq!(c.tournament(id).unwrap().played[0].games[0].result, Some(tournament::Outcome::Draw));
        // Rated once, from the one game between members.
        let ann = c.add(me, &Details { name: "Ann".into(), ..Details::default() }, Some(1500.0)).unwrap();
        let bob = c.add(me, &Details { name: "Bob".into(), ..Details::default() }, Some(1500.0)).unwrap();
        c.change_tournament(me, id, |t, _| {
            t.players[0].member = Some(ann);
            t.players[1].member = Some(bob);
            Ok(())
        })
        .unwrap();
        assert_eq!(c.rate_tournament(arb, id), Err(Error::NotDirector));
        // Round 1 of 5 has all its results, but four Rounds are still to come.
        assert_eq!(c.rate_tournament(me, id), Err(Error::Invalid("tournaments.error.not_over")));
        assert!(!c.tournament(id).unwrap().rated);
        c.change_tournament(me, id, |t, _| {
            t.rounds = 1;
            Ok(())
        })
        .unwrap();
        c.rate_tournament(me, id).unwrap();
        assert_eq!(c.log(0).unwrap()[0].why, "Autumn Swiss");
        assert_eq!(c.rate_tournament(me, id), Err(Error::Invalid("tournaments.error.rated")));
        c.remove_tournament(me, id).unwrap();
        assert!(c.tournaments().unwrap().is_empty());
    }

    #[test]
    fn an_online_tournament_rates_each_members_game_once_as_it_comes_home() {
        use crate::tournament::{self, Outcome, Status};
        let d = Tmp::new("home");
        let c = Club::create(&d.club(), "B", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let bo = c.add(me, &Details { name: "Bo".into(), ..Details::default() }, Some(1500.0)).unwrap();
        let cy = c.add(me, &Details { name: "Cy".into(), ..Details::default() }, Some(1500.0)).unwrap();
        let mut t = Tournament::new("Jul", tournament::System::Dutch { baku: false }, 2, "").unwrap();
        let id = c.add_tournament(me, &t).unwrap();
        assert_eq!(c.bring_home(me, id, &t), Err(Error::Invalid("tournaments.error.not_online")));
        c.change_tournament(me, id, |t, _| {
            t.online = "t-1".into();
            Ok(())
        })
        .unwrap();
        // The server's record: Bo, Cy and a guest; Bo beats Cy, the guest has the bye.
        for (n, m) in [("Bo", Some(bo)), ("Cy", Some(cy)), ("Guest", None)] {
            let p = t.register(tournament::Player { name: n.into(), member: m, ..tournament::Player::default() }).unwrap();
            t.set_status("", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        let rating = |m| c.member(m).unwrap().rating.rating;
        assert_eq!(c.bring_home(me, id, &t), Ok(0), "no result yet");
        let board = t.played[0].games.iter().position(|g| g.white != 2 && g.black != 2).unwrap();
        let g = t.played[0].games[board];
        t.set_result("", 0, board, Some(if g.white == 0 { Outcome::White } else { Outcome::Black }), "").unwrap();
        assert_eq!(c.bring_home(me, id, &t), Ok(1));
        assert!(rating(bo) > 1500.0 && rating(cy) < 1500.0);
        let home = c.tournament(id).unwrap();
        assert_eq!((home.online.as_str(), home.players.len(), home.played.len(), home.rated), ("t-1", 3, 1, false));
        assert_eq!(home.players[2].member, None, "the guest is a guest here too");
        // Brought home again, the same Game is not rated twice.
        let before = rating(bo);
        assert_eq!(c.bring_home(me, id, &t), Ok(0));
        assert_eq!(rating(bo), before);
        assert!(c.log(0).unwrap().iter().any(|e| e.why == "Jul" && e.what == "rating"));
    }

    #[test]
    fn a_bundle_from_another_club_is_linked_to_members_here_by_fide_id_and_not_rated() {
        use crate::tournament::{self, Status};
        let d = Tmp::new("import");
        let c = Club::create(&d.club(), "B", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let bo = c.add(me, &Details { name: "Bo".into(), fide_id: "1401234".into(), ..Details::default() }, Some(1500.0)).unwrap();
        let cy = c.add(me, &Details { name: "Cy".into(), ..Details::default() }, Some(1500.0)).unwrap();
        // Club A's Tournament, rated there: its member numbers are A's, and here name Mette and Cy.
        let mut t = Tournament::new("Joint open", tournament::System::Dutch { baku: false }, 1, "").unwrap();
        for (n, fide, m) in [("Bo", "1401234", me), ("Dan", "", cy)] {
            let p = t.register(tournament::Player { name: n.into(), fide_id: fide.into(), member: Some(m), ..tournament::Player::default() }).unwrap();
            t.set_status("", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        t.set_result("", 0, 0, Some(tournament::Outcome::White), "").unwrap();
        t.rated = true;
        let id = c.import_tournament(me, &t).unwrap();
        let got = c.tournament(id).unwrap();
        assert_eq!((got.players[0].member, got.players[1].member, got.rated), (Some(bo), None, false));
        // Dan is no member here, so there is nothing to rate and no member is touched.
        c.rate_tournament(me, id).unwrap();
        assert!(c.log(0).unwrap().iter().all(|e| e.why != "Joint open"));
    }

    #[test]
    fn a_damaged_tournament_or_league_leaves_the_rest_of_the_club_open() {
        let d = Tmp::new("damaged");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let good = c.add_tournament(me, &Tournament::new("Good", tournament::System::Dutch { baku: false }, 5, "").unwrap()).unwrap();
        c.add_league(me, &League::new("Division 1", 1, false, "").unwrap()).unwrap();
        c.db.execute("INSERT INTO tournaments (data) VALUES ('{\"name\": \"Broken\", \"players\": 7')", []).unwrap();
        c.db.execute("INSERT INTO leagues (data) VALUES ('not json')", []).unwrap();
        let v = c.view().unwrap();
        assert_eq!(v.members.len(), 1);
        assert_eq!(v.tournaments.iter().map(|t| (t.name.as_str(), t.damaged.is_some())).collect::<Vec<_>>(), [("", true), ("Good", false)]);
        assert_eq!(v.leagues.iter().map(|l| l.damaged.is_some()).collect::<Vec<_>>(), [true, false]);
        // The damaged one can be deleted, and the others still open.
        c.remove_tournament(me, v.tournaments[0].id).unwrap();
        assert_eq!(c.view().unwrap().tournaments.len(), 1);
        assert_eq!(c.tournament(good).unwrap().name, "Good");
    }

    #[test]
    fn a_copy_of_a_club_carries_no_lock_and_a_newer_file_is_not_opened() {
        let d = Tmp::new("copy");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let copy = d.0.join("copy.bragd-club");
        std::fs::copy(d.club(), &copy).unwrap();
        assert!(!lock_path(&copy).exists());
        drop(c);
        Connection::open(&copy).unwrap().pragma_update(None, "user_version", FORMAT.version() + 1).unwrap();
        assert_eq!(Club::open(&copy).err(), Some(Error::Newer));
    }
    /// Changing a member parses no Tournament or League again; changing one parses only it, and
    /// another process's change to the file has them all read again.
    #[test]
    fn the_club_page_reads_again_only_what_changed() {
        let d = Tmp::new("listing");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        let ids: Vec<i64> = (0..5).map(|i| c.add_tournament(me, &Tournament::new(&format!("T{i}"), tournament::System::Dutch { baku: false }, 5, "").unwrap()).unwrap()).collect();
        c.add_league(me, &League::new("Division 1", 1, false, "").unwrap()).unwrap();
        c.view().unwrap();
        PARSED.set(0);
        c.add(me, &Details { name: "Bo".into(), ..Details::default() }, None).unwrap();
        assert_eq!(c.view().unwrap().tournaments.len(), 5);
        assert_eq!(PARSED.get(), 0, "a member's change reads no Tournament");
        c.change_tournament(me, ids[2], |t, _| {
            t.name = "Renamed".into();
            Ok(())
        })
        .unwrap();
        PARSED.set(0);
        let v = c.view().unwrap();
        assert_eq!(PARSED.get(), 1);
        assert_eq!(v.tournaments.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["T4", "T3", "Renamed", "T1", "T0"]);
        let other = Connection::open(d.club()).unwrap();
        other.execute("UPDATE tournaments SET data = json_set(data, '$.name', 'Elsewhere') WHERE id = ?1", [ids[0]]).unwrap();
        PARSED.set(0);
        assert_eq!(c.view().unwrap().tournaments[4].name, "Elsewhere");
        assert_eq!(PARSED.get(), 6);
    }

    #[test]
    fn the_audit_log_comes_a_page_at_a_time() {
        let d = Tmp::new("log-pages");
        let c = Club::create(&d.club(), "K", System::Glicko2, "Mette").unwrap();
        let me = c.members().unwrap()[0].id;
        for i in 0..LOG_PAGE + 20 {
            c.set_rating(me, me, 1500.0 + i as f64, &format!("r{i}")).unwrap();
        }
        let v = c.view().unwrap();
        assert_eq!((v.log.len(), v.log_total), (LOG_PAGE, LOG_PAGE + 20));
        assert_eq!(v.log[0].why, format!("r{}", LOG_PAGE + 19));
        let rest = c.log(LOG_PAGE).unwrap();
        assert_eq!((rest.len(), rest[19].why.as_str()), (20, "r0"));
    }

}
