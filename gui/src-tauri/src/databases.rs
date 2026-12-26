//! Databases: a Foreign database read in place (`bragd_library::chess::Table`, or a go
//! `Collection`), the Libraries in the Library folder, their Slices, and a Game of either laid
//! out for replay. The page asks for the rows it shows (a window of a long list) and for one
//! Game; the open file stays open here while the window runs, so leaving the page keeps it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::lock;

use bragd_core::config::Config;
use bragd_core::t;
use bragd_helper::disk;
use bragd_gamefiles::chess::{self as reader, Format, pgn};
use bragd_gamefiles::go::Collection;
use bragd_gamefiles::chess::table::Query;
use bragd_library::chess::{self, Table, games::Limits};
use bragd_library::library::comment_text;
use bragd_library::library::{Library, NewGame, Stored, position_keys};
use bragd_library::player::{self, PlayerSummary, Seen};
use bragd_library::slice;
use serde::Serialize;
use serde_json::Value;

/// A file open as a Foreign database, and the last list asked of it.
pub struct OpenFile {
    path: PathBuf,
    reader: Reader,
    /// The query, how many games were read when it was answered, and its answer.
    last: Mutex<Option<(Query, usize, Vec<u32>)>>,
}

enum Reader {
    Table(Box<Table>),
    Go(Collection),
}

#[derive(Default)]
pub struct Databases {
    /// Shared, so a slow list or read of it holds up nothing else (`current`).
    pub file: Mutex<Option<Arc<OpenFile>>>,
    /// The last list asked of a Library: its file, the query, and the Games' ids.
    last: Mutex<Option<(PathBuf, slice::Query, Vec<i64>)>>,
}

/// The open file as the page shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub path: String,
    pub name: String,
    /// The Game family its Games belong to.
    pub family: String,
    pub family_name: String,
    /// Its Family is turned off in Settings: the page offers to turn it back on.
    pub family_off: bool,
    /// Downloaded (a Source's download, or in the Downloads folder): writing over it is
    /// discouraged.
    pub downloaded: bool,
    pub games: usize,
    pub done: bool,
    /// How far the reading has come, 0 to 1.
    pub read: f64,
    /// A line on how far: `1,204 Games read`, `stopped at the limit`, an error.
    pub status: String,
}

/// A Game as a list shows it.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RowView {
    /// What the page sends back to open it: the index in the file, or the Library's id.
    pub id: i64,
    /// Its place in the file or the Library, from 1.
    pub n: i64,
    pub white: String,
    pub black: String,
    pub white_elo: String,
    pub black_elo: String,
    pub result: String,
    pub date: String,
    pub event: String,
    pub eco: String,
    pub opening: String,
    pub moves: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub total: usize,
    pub rows: Vec<RowView>,
    /// The names of the two Sides, for the `white` and `black` columns: Red and Black for
    /// xiangqi, Sente and Gote for shogi.
    pub sides: [String; 2],
    /// The `eco` column's heading where it holds something else: a backgammon game's match
    /// length, a tafl game's Variant. Empty: ECO.
    pub eco_head: String,
}

/// The names of the Sides of `family`, the one in the `white` column first.
pub fn sides(family: &str) -> [String; 2] {
    let keys = match family {
        "xiangqi" => ["red", "black"],
        "shogi" => ["sente", "gote"],
        "senet" => ["evens", "odds"],
        "ur" => ["light", "dark"],
        "tafl" => ["attackers", "defenders"],
        _ => ["white", "black"],
    };
    keys.map(|k| t!(&format!("side.{k}")))
}

/// A Game laid out for replay: a step for the start and one for each move of the main line.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Replay {
    pub title: String,
    pub family: String,
    /// The Variant (`bragd-games`' key) whose board draws each step's position; empty when its
    /// positions cannot be drawn, and only the moves are listed.
    pub variant: String,
    pub headers: Vec<(String, String)>,
    /// A Game played again from its start (every Family but a chess file's): the start (`None`:
    /// the Variant's usual one) and every entry; each step plays `Step::upto` of them.
    pub initial: Option<String>,
    pub entries: Vec<String>,
    pub steps: Vec<Step>,
    pub result: String,
    /// The first move that could not be played.
    pub error: String,
    /// ChessBase's evaluation profile as a line to draw (`Evp`).
    pub evp: Option<Evp>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// `12. Nf3`, `12… Nf6`; empty for the start.
    pub label: String,
    /// The position after it, in the Family's notation.
    pub fen: Option<String>,
    /// Else how many of `Replay::entries` lead to it.
    pub upto: Option<usize>,
    pub comment: String,
    /// Where it is on the evaluation graph, from 0 to `Evp::width`.
    pub evp_x: Option<f64>,
}

/// An evaluation profile as an SVG polyline in a `width` × `height` box, White's advantage up;
/// the middle line is equality.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evp {
    pub width: f64,
    pub height: f64,
    pub points: String,
}

const EVP_W: f64 = 240.0;
const EVP_H: f64 = 48.0;

pub fn family_of(format: Format) -> &'static str {
    match format {
        Format::Pdn => "draughts",
        Format::Xiangqi => "xiangqi",
        Format::Kif | Format::Csa => "shogi",
        Format::Sgf => "go",
        Format::Senet => "senet",
        Format::Ur => "ur",
        Format::Backgammon => "backgammon",
        Format::Tafl => "tafl",
        _ => "chess",
    }
}

/// Whether `path` was downloaded: a Source's download, or a file in the Downloads folder.
pub fn downloaded(path: &Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let helper = bragd_helper::folder();
    let downloads = bragd_core::dirs::home_dir().map(|h| h.join("Downloads"));
    [helper, downloads].into_iter().flatten().any(|d| path.starts_with(d.canonicalize().unwrap_or(d)))
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl OpenFile {
    /// The file at `path`, unpacked no further than an import may (`knowledge.max_unpack_ratio`).
    pub fn open(path: &Path, cfg: &Config) -> Result<OpenFile, String> {
        let reader = if chess::format(path) == Some(Format::Sgf) && !chess::is_backgammon_sgf(path) {
            Reader::Go(chess::go_games(path).map_err(|e| e.to_string())?)
        } else {
            Reader::Table(Box::new(Table::open_with(path, Limits { ratio: cfg.knowledge.max_unpack_ratio, ..Limits::default() }).map_err(|e| e.to_string())?))
        };
        Ok(OpenFile { path: path.to_path_buf(), reader, last: Mutex::default() })
    }

    fn family(&self) -> &'static str {
        match &self.reader {
            Reader::Table(t) => family_of(t.format),
            Reader::Go(_) => "go",
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How far the file is read.
    pub fn progress(&self) -> bragd_gamefiles::Progress {
        match &self.reader {
            Reader::Table(t) => t.progress(),
            Reader::Go(c) => c.progress(),
        }
    }

    pub fn view(&self, cfg: &Config) -> FileView {
        let (p, missing) = match &self.reader {
            Reader::Table(t) => (t.progress(), t.missing()),
            Reader::Go(c) => (c.progress(), 0),
        };
        let status = if let Some(e) = &p.error {
            t!("db.read_error", "why" => e)
        } else if p.capped {
            t!("db.capped", "games" => p.games)
        } else if p.done && missing > 0 {
            format!("{}. {}", bragd_core::tn!("db.games", p.games), t!("db.cut", "games" => missing))
        } else if p.done {
            bragd_core::tn!("db.games", p.games)
        } else {
            t!("db.reading", "games" => p.games)
        };
        let family = self.family();
        FileView {
            path: self.path.display().to_string(),
            name: file_name(&self.path),
            family: family.into(),
            family_name: t!(&format!("family.{family}")),
            family_off: !cfg.family_shown(family),
            downloaded: downloaded(&self.path),
            games: p.games,
            done: p.done,
            read: if p.done || p.size == 0 { 1.0 } else { p.read as f64 / p.size as f64 },
            status,
        }
    }

    /// The rows `from`.. of the games `q` lets through, at most `count` of them.
    pub fn rows(&self, q: &Query, from: usize, count: usize) -> Rows {
        match &self.reader {
            Reader::Table(t) => {
                let p = t.progress();
                let games = p.games;
                // While the file is still being read, filtered and sorted again only once it has
                // grown by a quarter (or 1000 games), so a big file costs about twice its size
                // in all, not its size at every poll.
                let fresh = |n: usize| n == games || (!p.done && games < n + n / 4 + 1000);
                let mut last = lock(&self.last);
                if !matches!(&*last, Some((lq, n, _)) if lq == q && fresh(*n)) {
                    *last = Some((q.clone(), games, t.query(q)));
                }
                let ids = last.as_ref().map(|l| &l.2[..]).unwrap_or_default();
                let rows = ids.iter().skip(from).take(count).filter_map(|&i| t.row(i)).map(|r| RowView {
                    id: r.n as i64 - 1,
                    n: r.n as i64,
                    white: r.white,
                    black: r.black,
                    white_elo: r.white_elo.map(|e| e.to_string()).unwrap_or_default(),
                    black_elo: r.black_elo.map(|e| e.to_string()).unwrap_or_default(),
                    result: r.result,
                    date: r.date,
                    event: r.event,
                    // A backgammon game's match length, a tafl game's ruleset (`Head::opening`).
                    eco: match t.format {
                        Format::Backgammon => r.opening.clone(),
                        Format::Tafl => t!(&format!("variant.{}", r.opening)),
                        _ => r.eco,
                    },
                    opening: r.opening,
                    moves: r.moves,
                });
                let eco_head = match t.format {
                    Format::Backgammon => t!("db.col.match"),
                    Format::Tafl => t!("play.variant"),
                    _ => String::new(),
                };
                Rows { total: ids.len(), rows: rows.collect(), sides: sides(family_of(t.format)), eco_head }
            }
            Reader::Go(c) => {
                // shortcut: a go file is filtered by player only and not sorted; enough for the
                // archives of a few thousand games read so far.
                let player = q.player.trim().to_lowercase();
                let all: Vec<_> = c.games(0, usize::MAX).into_iter().filter(|g| player.is_empty() || g.white.to_lowercase().contains(&player) || g.black.to_lowercase().contains(&player)).collect();
                let rows = all.iter().skip(from).take(count).map(|g| RowView {
                    id: g.n as i64 - 1,
                    n: g.n as i64,
                    white: g.white.clone(),
                    black: g.black.clone(),
                    white_elo: g.white_rank.clone(),
                    black_elo: g.black_rank.clone(),
                    result: g.result.clone(),
                    date: g.date.clone(),
                    event: g.event.clone(),
                    eco: String::new(),
                    opening: g.name.clone(),
                    moves: g.moves,
                });
                Rows { total: all.len(), rows: rows.collect(), sides: sides("go"), eco_head: String::new() }
            }
        }
    }

    /// The summary of the player `name` over the Games read so far.
    pub fn player(&self, name: &str) -> PlayerSummary {
        let family = self.family();
        let seen: Vec<Seen> = match &self.reader {
            Reader::Table(t) => {
                let q = Query { player: name.to_string(), ..Default::default() };
                t.query(&q)
                    .into_iter()
                    .filter_map(|i| t.row(i))
                    .map(|r| Seen {
                        id: r.n as i64 - 1,
                        family: family.into(),
                        date: r.date,
                        white: r.white,
                        black: r.black,
                        white_elo: r.white_elo.map(i64::from),
                        black_elo: r.black_elo.map(i64::from),
                        eco: r.eco,
                        opening: r.opening,
                        result: r.result,
                    })
                    .collect()
            }
            Reader::Go(c) => c
                .games(0, usize::MAX)
                .into_iter()
                .map(|g| Seen { id: g.n as i64 - 1, family: "go".into(), date: g.date, white: g.white, black: g.black, result: g.result, ..Default::default() })
                .collect(),
        };
        player::summary(name, seen)
    }

    /// Game `i` (from 0) for replay.
    pub fn game(&self, i: u32) -> Result<Replay, String> {
        match &self.reader {
            Reader::Table(t) if bragd_library::records::reads(t.format) => {
                let read = bragd_library::records::read_at(t, i).map_err(unread)?;
                let mut r = new_replay(read.game);
                // What the record says of why it stops comes before what its replay found.
                use bragd_library::records::Stop;
                match read.stop {
                    Some(Stop::Word(w)) => r.error = t!("db.unplayable", "move" => w),
                    Some(Stop::Unsupported(what)) => r.error = t!("db.unsupported", "what" => what),
                    Some(Stop::Tag(tag)) => r.error = t!("db.bad_tag", "tag" => tag),
                    None => {}
                }
                Ok(r)
            }
            Reader::Table(t) => Ok(replay(&t.game(i).map_err(unread)?, family_of(t.format))),
            Reader::Go(c) => {
                c.info(i as usize).ok_or_else(|| t!("db.no_game"))?;
                Ok(new_replay(NewGame::from_go(&c.game(i as usize).map_err(|e| e.to_string())?)))
            }
        }
    }
}

/// Why a Game of a file could not be read, in words: one too long to read whole says so in the
/// user's language, whatever its format (#777).
fn unread(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::FileTooLarge { t!("db.too_long") } else { e.to_string() }
}

/// A Game read from a file, laid out for replay as it would be once in a Library: its moves
/// as a Library keeps them, a word each.
fn new_replay(g: NewGame) -> Replay {
    let moves = g.moves.iter().flat_map(|m| m.split_whitespace().map(String::from)).collect();
    let s = Stored { family: g.family, variant: g.variant, start: g.start, moves, result: g.result, headers: g.headers.into_iter().map(|(k, v)| (k, v.into())).collect(), notes: g.notes, id: 0 };
    stored_replay(&s, &g.keys)
}

/// The Variant whose board draws a Game of `family` with `variant_tag`.
fn board_variant(family: &str, variant_tag: Option<&str>) -> &'static str {
    let tag: String = variant_tag.unwrap_or("").chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    match family {
        "chess" if tag.contains("960") || tag.contains("fischer") => "chess960",
        "chess" if tag.is_empty() || tag == "standard" || tag == "fromposition" => "chess",
        "shogi" => "shogi",
        "xiangqi" => "xiangqi",
        _ => "",
    }
}

fn header<'a>(tags: &'a [(String, String)], k: &str) -> &'a str {
    tags.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.trim()).filter(|v| !v.is_empty() && *v != "?").unwrap_or("?")
}

/// The players, the one who moves first first (Black in go).
fn title(tags: &[(String, String)], family: &str) -> String {
    let (a, b) = if family == "go" { ("Black", "White") } else { ("White", "Black") };
    format!("{} – {}", header(tags, a), header(tags, b))
}

fn comment(before: &str, after: &str) -> String {
    [comment_text(before), comment_text(after)].into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `g`'s main line laid out for replay, with its comments and evaluation profile.
pub fn replay(g: &pgn::Game, family: &str) -> Replay {
    let line = g.main_line();
    let profile = g.eval_profile.as_ref().filter(|p| p.centipawns.len() > 1);
    // The ply each point stands for: the profile's start, then one a ply.
    let x_of = |ply: usize| profile.and_then(|p| ply.checked_sub(p.start_ply as usize)).filter(|&i| profile.is_some_and(|p| i < p.centipawns.len())).map(|i| i as f64 * EVP_W / (profile.map_or(1, |p| p.centipawns.len()) - 1) as f64);
    let mut steps = vec![Step { label: String::new(), fen: Some(g.start.clone()), comment: comment_text(&g.comment), evp_x: x_of(0), upto: None }];
    for (ply, &i) in line.iter().enumerate() {
        let n = &g.nodes[i as usize];
        let label = if n.white { format!("{}. {}", n.number, n.san) } else { format!("{}… {}", n.number, n.san) };
        let nags = reader::nags(&n.nags).0;
        steps.push(Step { label: format!("{label}{nags}"), fen: n.fen.clone(), comment: comment(&n.before, &n.after), evp_x: x_of(ply + 1), upto: None });
    }
    let variant = board_variant(family, g.tag("Variant"));
    // A board only when the start replays there; else the moves alone.
    let variant = if !variant.is_empty() && bragd_games::replay::<&str>(variant, Some(&g.start), &[]).is_ok() { variant } else { "" };
    let evp = profile.map(|p| {
        let n = p.centipawns.len();
        let points = p
            .centipawns
            .iter()
            .enumerate()
            .map(|(i, &cp)| {
                let v = cp.clamp(-pgn::EVAL_CAP, pgn::EVAL_CAP) as f64 / pgn::EVAL_CAP as f64;
                format!("{:.1},{:.1}", i as f64 * EVP_W / (n - 1) as f64, EVP_H / 2.0 * (1.0 - v))
            })
            .collect::<Vec<_>>()
            .join(" ");
        Evp { width: EVP_W, height: EVP_H, points }
    });
    Replay {
        title: title(&g.tags, family),
        family: family.into(),
        variant: variant.into(),
        headers: g.tags.clone(),
        steps,
        result: g.result.clone(),
        error: g.error.clone().map(|e| t!("db.unplayable", "move" => e)).unwrap_or_default(),
        evp,
        ..Default::default()
    }
}

/// A Game from a Library, laid out for replay, with its Comments and NAGs; `keys`: its positions'
/// keys (`Library::keys`). Chess Games are read again as PGN, so each step has its position;
/// the other Families are played again from their start (`replay::steps`).
pub fn stored_replay(s: &Stored, keys: &[u64]) -> Replay {
    let mut r = stored_steps(s, keys);
    if let (Some(step), Some(line)) = (r.steps.first_mut(), match_line(&r.headers)) {
        step.comment = line;
    }
    for n in &s.notes {
        if let Some(step) = r.steps.get_mut(n.ply) {
            step.comment = n.comment.clone();
            step.label.push_str(&reader::nags(&n.nags).0);
        }
    }
    r
}

/// A backgammon game's place in its match, from its headers (`records::MATCH_LENGTH`): the score
/// before it and whether it is the Crawford game; none in money play.
fn match_line(headers: &[(String, String)]) -> Option<String> {
    use bragd_library::records::{CRAWFORD, MATCH_LENGTH, SCORE};
    let get = |k: &str| headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let length = get(MATCH_LENGTH)?.parse::<u16>().ok().filter(|&n| n > 0)?;
    let (white, black) = get(SCORE)?.split_once('-')?;
    let line = t!("db.match_score", "white" => white, "black" => black, "length" => length);
    Some(if get(CRAWFORD).is_some() { format!("{line} {}", t!("db.crawford")) } else { line })
}

fn stored_steps(s: &Stored, keys: &[u64]) -> Replay {
    let headers: Vec<(String, String)> = s.headers.iter().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), String::from))).collect();
    if s.family == "chess" {
        let mut text: String = headers.iter().filter(|(k, _)| !k.eq_ignore_ascii_case("FEN")).map(|(k, v)| format!("[{k} \"{}\"]\n", pgn::tag_value(v))).collect();
        if let Some(fen) = &s.start {
            text.push_str(&format!("[FEN \"{fen}\"]\n[SetUp \"1\"]\n"));
        }
        text.push('\n');
        for (i, m) in s.moves.iter().enumerate() {
            if i % 2 == 0 {
                text.push_str(&format!("{}. ", i / 2 + 1));
            }
            text.push_str(m);
            text.push(' ');
        }
        text.push_str(&s.result);
        let mut r = replay(&pgn::parse(&text), "chess");
        if s.variant != "chess" {
            r.variant = board_variant("chess", Some(&s.variant)).into();
        }
        return r;
    }
    let r = Replay { title: title(&headers, &s.family), family: s.family.clone(), headers, result: s.result.clone(), ..Default::default() };
    let Some(p) = bragd_library::replay::steps(s, keys) else {
        // A Variant Bragd does not play: its moves as the file wrote them.
        let mut steps = vec![Step::default()];
        steps.extend(s.moves.iter().enumerate().map(|(i, m)| Step { label: format!("{}. {m}", i + 1), ..Default::default() }));
        return Replay { steps, error: t!("db.no_board"), ..r };
    };
    // Each move has a key; a move that could not be played ends the Game there.
    let short = p.steps.len() <= keys.len();
    let error = if short { t!("db.unplayable", "move" => s.moves.get(p.steps.len() - 1).map_or("?", String::as_str)) } else { String::new() };
    let steps = p.steps.into_iter().map(|(upto, label)| Step { label, upto: Some(upto), ..Default::default() }).collect();
    Replay { variant: p.variant, initial: p.initial, entries: p.entries, steps, error, ..r }
}

// ---------------------------------------------------------------- Libraries

/// The `*.bragd` files in the Library folder, sorted; none is opened.
pub fn library_files(cfg: &Config) -> Vec<PathBuf> {
    let Some(dir) = library_folder(cfg) else { return vec![] };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "bragd")).collect();
    files.sort();
    files
}

/// The folder Libraries are kept in.
pub fn library_folder(cfg: &Config) -> Option<PathBuf> {
    bragd_helper::default_library(cfg)?.parent().map(Path::to_path_buf)
}

/// The Library the page names by `path`, refused unless it is a `*.bragd` file right in the
/// Library folder: the page only ever names one `libraries` listed, and no other file is opened,
/// made or rewritten for it. `new` lets a Library that is not there yet be named (a match's).
pub fn library_at(cfg: &Config, path: &str, new: bool) -> Result<PathBuf, String> {
    // Never shown in normal use: the page names only Libraries it was given.
    let refused = || format!("{path} is not a Library in the Library folder");
    let dir = library_folder(cfg).ok_or_else(|| t!("app.no_folder"))?;
    if new {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    let dir = dir.canonicalize().map_err(|_| refused())?;
    let p = Path::new(path);
    let (Some(name), Some(parent)) = (p.file_name(), p.parent()) else { return Err(refused()) };
    if p.extension().is_none_or(|e| e != "bragd") || parent.canonicalize().ok().as_deref() != Some(dir.as_path()) {
        return Err(refused());
    }
    let at = dir.join(name);
    match at.canonicalize() {
        // A link in the folder to a file elsewhere is refused too.
        Ok(real) if real.parent() == Some(dir.as_path()) && real.is_file() => Ok(at),
        Err(e) if new && e.kind() == std::io::ErrorKind::NotFound => Ok(at),
        _ => Err(refused()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    pub path: String,
    pub name: String,
    pub games: u64,
    pub size: String,
    /// Games merged from more than one Source.
    pub duplicates: usize,
    pub near_duplicates: usize,
    pub slices: Vec<SliceView>,
    pub error: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceView {
    pub library: String,
    pub name: String,
    /// Its query, with the position key as text (JavaScript numbers lose a u64).
    pub query: Value,
    pub materialised: bool,
    pub path: String,
    /// The Game families whose Games it can hold: its own, its Variant's, or else those its
    /// Library holds. Empty: any (an empty Library).
    pub families: Vec<String>,
}

/// The most Duplicates and Near-duplicates the review lists.
const REVIEW: usize = 500;

/// Every `*.bragd` file in the Library folder, by name, its Games, Duplicates and
/// Near-duplicates counted for `family`'s page (every Family with None).
pub fn libraries(cfg: &Config, family: Option<&str>) -> Vec<LibraryView> {
    library_files(cfg)
        .iter()
        .map(|p| {
            let mut v = LibraryView { path: p.display().to_string(), name: file_name(p), games: 0, size: bragd_core::i18n::bytes(disk::size(p)), duplicates: 0, near_duplicates: 0, slices: vec![], error: String::new() };
            match Library::open(p) {
                Ok(lib) => {
                    v.games = lib.count_of(family).unwrap_or(0);
                    v.size = bragd_core::i18n::bytes(lib.size());
                    v.duplicates = lib.merged_count(family).map_or(0, |n| n as usize);
                    v.near_duplicates = lib.near_duplicate_count(family).map_or(0, |n| n as usize);
                    v.slices = lib
                        .slices()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|s| {
                            let q = s.query.clone();
                            slice_view(p, s, || lib.families_of(&q).unwrap_or_default())
                        })
                        .collect();
                }
                Err(e) => v.error = e.to_string(),
            }
            v
        })
        .collect()
}

pub fn slice_view(library: &Path, s: slice::Slice, held: impl FnOnce() -> Vec<String>) -> SliceView {
    SliceView {
        library: library.display().to_string(),
        families: slice_families(&s.query, held),
        query: query_out(&s.query),
        name: s.name,
        materialised: s.materialised,
        path: s.path.map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

/// The Families a Slice of `q` can hold: its Family, else its Variant's, else `held()`, those of
/// the Games it holds now.
fn slice_families(q: &slice::Query, held: impl FnOnce() -> Vec<String>) -> Vec<String> {
    let of_variant = || q.variant.as_deref().and_then(bragd_games::Variant::from_key).map(|v| v.family().key().to_string());
    match q.family.clone().filter(|f| !f.is_empty()).or_else(of_variant) {
        Some(f) => vec![f],
        None => held(),
    }
}

/// A Slice's query for the page: the position key as text.
pub fn query_out(q: &slice::Query) -> Value {
    let mut v = serde_json::to_value(q).unwrap_or_default();
    v["position"] = q.position.map_or(Value::Null, |p| Value::String(p.to_string()));
    v
}

/// A Slice's query from the page: empty texts are no condition.
pub fn query_in(mut v: Value) -> Result<slice::Query, String> {
    let position = v.get("position").and_then(|p| p.as_str().map(String::from).or_else(|| p.as_u64().map(|n| n.to_string())));
    v["position"] = Value::Null;
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !matches!(x, Value::String(s) if s.trim().is_empty()));
    }
    let mut q: slice::Query = serde_json::from_value(v).map_err(|e| e.to_string())?;
    q.players.retain(|p| !p.trim().is_empty());
    q.position = position.filter(|p| !p.is_empty()).map(|p| p.parse().map_err(|_| t!("db.bad_position"))).transpose()?;
    Ok(q)
}

/// The key a Library finds a position by (`slice::Query::position`), as `position_keys` makes it.
pub fn position_key(family: &str, fen: &str) -> Result<String, String> {
    if family == "chess" && pgn::board(fen).is_none() {
        return Err(t!("db.bad_position"));
    }
    Ok(position_keys(family, &[fen.to_string()])[0].to_string())
}

fn row_of(lib: &Library, id: i64) -> RowView {
    let l = lib.listed(id).unwrap_or_default();
    let get = |k: &str| l.headers.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    RowView {
        id,
        n: id,
        white_elo: get("WhiteElo"),
        black_elo: get("BlackElo"),
        result: Some(l.result.clone()).filter(|r| !r.is_empty()).unwrap_or_else(|| get("Result")),
        date: get("Date"),
        event: get("Event"),
        eco: get("ECO"),
        opening: get("Opening"),
        moves: l.plies.div_ceil(2) as u32,
        // The players as the Library reads them (`Red` is xiangqi's first Side).
        white: l.white,
        black: l.black,
    }
}

impl Databases {
    /// The Foreign database open now, held apart from the slot, so the slot's lock is never
    /// kept while it is listed or read.
    pub fn current(&self) -> Result<Arc<OpenFile>, String> {
        lock(&self.file).clone().ok_or_else(|| t!("db.none_open"))
    }

    /// The Games of the Library at `path` that `q` lets through, rows `from`.., at most `count`.
    pub fn library_rows(&self, path: &Path, q: &slice::Query, from: usize, count: usize) -> Result<Rows, String> {
        let lib = Library::open(path).map_err(|e| e.to_string())?;
        let mut last = lock(&self.last);
        // Asked again from the first row: the Library may have grown.
        if from == 0 || !matches!(&*last, Some((p, lq, _)) if p == path && lq == q) {
            *last = Some((path.to_path_buf(), q.clone(), lib.find(q).map_err(|e| e.to_string())?));
        }
        let ids = last.as_ref().map(|l| &l.2[..]).unwrap_or_default();
        Ok(Rows { total: ids.len(), rows: ids.iter().skip(from).take(count).map(|&id| row_of(&lib, id)).collect(), sides: sides(q.family.as_deref().unwrap_or("")), eco_head: String::new() })
    }
}

/// The Duplicates and Near-duplicates of a Library, for review.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// Games merged from several Sources, with their Sources.
    pub duplicates: Vec<(RowView, Vec<String>)>,
    /// The shorter Game, then the longer one.
    pub near: Vec<(RowView, RowView)>,
}

/// The Duplicates and Near-duplicates of `family` (every Family with None).
pub fn review(path: &Path, family: Option<&str>) -> Result<Review, String> {
    let lib = Library::open(path).map_err(|e| e.to_string())?;
    let e = |e: bragd_library::library::Error| e.to_string();
    let duplicates = lib
        .merged(REVIEW, family)
        .map_err(e)?
        .into_iter()
        .map(|id| (row_of(&lib, id), lib.sources(id).unwrap_or_default().into_iter().map(|(s, r, _)| format!("{s}: {}", r.rsplit(['/', '\\']).next().unwrap_or(&r))).collect()))
        .collect();
    let near = lib.near_duplicates(REVIEW, family).map_err(e)?.into_iter().map(|(a, b)| (row_of(&lib, a), row_of(&lib, b))).collect();
    Ok(Review { duplicates, near })
}

/// Keeps a Slice as a separate copy: `<name>.bragd` beside its Library.
pub fn materialise(library: &Path, name: &str) -> Result<String, String> {
    let lib = Library::open(library).map_err(|e| e.to_string())?;
    let out = library.with_file_name(format!("{}.bragd", crate::files::stem(name)));
    lib.materialise(name, &out).map_err(|e| e.to_string())?;
    Ok(out.display().to_string())
}

/// Every Slice of every Library, for the sidebar: no Games are counted, and a Library's Games are
/// read only for a Slice that names neither a Family nor a Variant.
pub fn all_slices(cfg: &Config) -> BTreeMap<String, Vec<SliceView>> {
    let mut out: BTreeMap<String, Vec<SliceView>> = BTreeMap::new();
    for p in library_files(cfg) {
        let Ok(lib) = Library::open(&p) else { continue };
        for s in lib.slices().unwrap_or_default() {
            let q = s.query.clone();
            let s = slice_view(&p, s, || lib.families_of(&q).unwrap_or_default());
            if s.families.is_empty() {
                out.entry(String::new()).or_default().push(s);
                continue;
            }
            for f in &s.families {
                out.entry(f.clone()).or_default().push(s.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_laid_out_with_its_comments_and_profile() {
        let g = pgn::parse("[White \"A\"]\n[Black \"B\"]\n\n{[%evp 0,20,-40,1500] Start} 1. e4 {Good} e5 2. Nf3 *");
        let r = replay(&g, "chess");
        assert_eq!(r.title, "A – B");
        assert_eq!(r.variant, "chess");
        assert_eq!(r.steps.len(), 4);
        assert_eq!(r.steps[1].label, "1. e4");
        assert_eq!(r.steps[1].comment, "Good");
        assert_eq!(r.steps[2].label, "1… e5");
        // Machine commands are left out, as in a Library replay.
        let g2 = pgn::parse("{[%clk 0:05:00] Start} 1. e4 { [%eval 0.17] [%clk 0:03:00] } e5 { Sharp [%clk 0:02:58] reply. } *");
        let r2 = replay(&g2, "chess");
        assert_eq!([r2.steps[0].comment.as_str(), &r2.steps[1].comment, &r2.steps[2].comment], ["Start", "", "Sharp reply."]);
        assert!(r.steps[3].fen.as_deref().unwrap().starts_with("rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2"));
        let evp = r.evp.unwrap();
        // From the start position, a point a ply: the last capped at the top.
        assert_eq!(evp.points.split(' ').count(), 3);
        assert!(evp.points.ends_with(",0.0"), "{}", evp.points);
        assert_eq!((r.steps[0].evp_x, r.steps[2].evp_x, r.steps[3].evp_x), (Some(0.0), Some(EVP_W), None));
    }

    /// A SCID index cut short says how many of its Games are not there.
    #[test]
    fn a_file_cut_short_says_so_when_opened_in_place() {
        let d = std::env::temp_dir().join(format!("bragd-cut-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("t.si4");
        for ext in ["si4", "sg4", "sn4"] {
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bragd-gamefiles/src/chess/scid-test/test").with_extension(ext), path.with_extension(ext)).unwrap();
        }
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(1592 / 2).unwrap();
        let cfg = Config::default();
        let file = OpenFile::open(&path, &cfg).unwrap();
        while !file.view(&cfg).done {
            std::thread::yield_now();
        }
        let status = file.view(&cfg).status;
        let _ = std::fs::remove_dir_all(&d);
        assert!(status.contains("13") && status.ends_with(&t!("db.cut", "games" => 17)), "{status}");
    }

    /// A Senet or Ur file opened in place lists its Games under its own Family and steps
    /// through each on its board to its last turn.
    #[test]
    fn senet_and_ur_files_open_in_place_on_their_boards() {
        let cfg = Config::default();
        for (name, family, variant) in [("senet-test/full.senet", "senet", "senet"), ("ur-test/masters.ur", "ur", "ur-masters")] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bragd-gamefiles/src").join(name);
            let file = OpenFile::open(&path, &cfg).unwrap();
            while !file.view(&cfg).done {
                std::thread::yield_now();
            }
            assert_eq!((file.view(&cfg).family.as_str(), file.view(&cfg).games), (family, 1), "{name}");
            let r = file.game(0).unwrap();
            assert_eq!((r.family.as_str(), r.variant.as_str(), r.error.as_str()), (family, variant, ""), "{name}");
            assert!(r.steps.len() > 20 && r.steps.last().unwrap().upto == Some(r.entries.len()), "{name}");
            assert!(bragd_games::replay(&r.variant, r.initial.as_deref(), &r.entries).is_ok(), "{name}");
        }
        assert_eq!(sides("ur"), [t!("side.light"), t!("side.dark")]);
    }

    /// A backgammon match file and a tafl record open in place under their Families; a match's
    /// game starts with its score, the Crawford game says so, and a record whose rules Bragd
    /// does not play says which.
    #[test]
    fn backgammon_and_tafl_files_open_in_place_on_their_boards() {
        let cfg = Config::default();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bragd-gamefiles/src");
        let open = |p: &Path| {
            let file = OpenFile::open(p, &cfg).unwrap();
            while !file.view(&cfg).done {
                std::thread::yield_now();
            }
            file
        };
        for name in ["backgammon-test/club.mat", "backgammon-test/club.sgf"] {
            let file = open(&src.join(name));
            assert_eq!(file.view(&cfg).family, "backgammon", "{name}");
            let r = file.game(0).unwrap();
            assert_eq!((r.variant.as_str(), r.error.as_str()), ("backgammon", ""), "{name}");
            assert!(r.steps.len() > 5 && r.steps[0].comment.contains(&*t!("db.match_score", "white" => 0, "black" => 0, "length" => if name.ends_with("mat") { 3 } else { 5 })), "{name}: {}", r.steps[0].comment);
        }
        let file = open(&src.join("backgammon-test/club.mat"));
        assert!(file.game(1).unwrap().steps[0].comment.ends_with(&*t!("db.crawford")));
        let file = open(&src.join("tafl-test/brandubh.otg"));
        let r = file.game(0).unwrap();
        assert_eq!((file.view(&cfg).family.as_str(), r.variant.as_str(), r.steps.len(), r.error.as_str()), ("tafl", "brandubh", 7, ""));
        assert_eq!(sides("tafl"), [t!("side.attackers"), t!("side.defenders")]);
        let d = std::env::temp_dir().join(format!("bragd-otg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let unsupported = d.join("unsupported.otg");
        std::fs::write(&unsupported, "[attackers:Anna]\n[rules:dim:7 cenp:t start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n\n1. b4-b6 *\n").unwrap();
        let r = open(&unsupported).game(0).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        assert!(r.error.starts_with(&t!("db.unsupported", "what" => "").replace(".", "")), "{}", r.error);
    }

    /// A Game too long to read whole says so in the user's language, in every format, and is
    /// never shown cut short; a match's Games after it open (#777).
    #[test]
    fn a_game_too_long_to_read_whole_says_so() {
        let cfg = Config::default();
        let d = std::env::temp_dir().join(format!("bragd-too-long-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let pad = |lead: &str| format!("{lead}{}\n", "x".repeat(999)).repeat(17_000);
        let turn = "  1) 31: 8/5 6/5                    42: 8/4 6/4\n";
        let files = [
            ("a.csa", format!("V2.2\nPI\n+\n+7776FU\n{}-3334FU\n%TORYO\n", pad("'")), 0),
            ("a.kif", format!("手合割：平手\n手数----指手--\n{}   1 ７六歩(77)\n", pad("*")), 0),
            ("a.senet", format!("[Game \"Senet\"]\n[White \"Anna\"]\n\n1. 1: 4-5 {{{}}}\n", pad("")), 0),
            ("a.mat", format!(" 0 point match\n\n Game 1\n A : 0   B : 0\n{turn}\n Game 2\n A : 0   B : 0\n{}\n Game 3\n A : 0   B : 0\n{turn}", turn.repeat(360_000)), 1),
            ("a.otg", format!("[attackers:Anna]\n[rules:dim:7 name:Brandubh start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n\n1. b4-b6 e4-e6\n[{}]\n", pad("")), 0),
        ];
        for (name, text, long) in files {
            let path = d.join(name);
            std::fs::write(&path, text).unwrap();
            let file = OpenFile::open(&path, &cfg).unwrap();
            while !file.view(&cfg).done {
                std::thread::yield_now();
            }
            assert_eq!(file.game(long).err(), Some(t!("db.too_long")), "{name}");
            if name == "a.mat" {
                assert_eq!(file.view(&cfg).games, 3);
                let r = file.game(2).unwrap();
                assert_eq!((r.error.as_str(), r.entries.len()), ("", 4), "{name}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_stored_chess_game_replays_on_the_board() {
        let s = Stored { id: 1, family: "chess".into(), variant: "chess".into(), moves: vec!["e4".into(), "e5".into(), "Qh5".into()], result: "*".into(), ..Default::default() };
        let r = stored_replay(&s, &[]);
        assert_eq!((r.variant.as_str(), r.steps.len()), ("chess", 4));
        assert_eq!(r.steps[3].label, "2. Qh5");
        // A line break in a header stays in its tag: it forges no moves.
        let mut headers = serde_json::Map::new();
        headers.insert("White".into(), "Smith\n\n1. a4".into());
        let broken = Stored { headers, ..s.clone() };
        let r = stored_replay(&broken, &[]);
        assert_eq!((r.steps.len(), r.steps[3].label.as_str(), r.error.as_str()), (4, "2. Qh5", ""));
        // A Variant Bragd does not play lists its moves.
        let d = Stored { family: "draughts".into(), variant: "gametype-23".into(), moves: vec!["9-13".into()], ..s };
        let r = stored_replay(&d, &[]);
        assert_eq!((r.variant.as_str(), r.steps.len(), r.error.is_empty()), ("", 2, false));
    }

    /// A go or draughts Game from a Library steps through on its board, its moves in its
    /// Family's notation; one cut short says where.
    #[test]
    fn a_stored_game_of_every_family_replays_on_its_board() {
        let d = std::env::temp_dir().join(format!("bragd-every-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut lib = Library::open(&d.join("e.bragd")).unwrap();
        let go = NewGame::from_go(&bragd_gamefiles::go::parse(b"(;FF[4]GM[1]SZ[9];B[ee]C[Centre];W[gc];B[])"));
        let draughts = bragd_library::library::read_game(Format::Pdn, b"[GameType \"20\"]\n\n1. 32-28 19-23 2. 28x19 14x23 *");
        for g in [&go, &draughts] {
            lib.add(g, "test", &g.variant).unwrap();
        }
        for (id, g) in (1..).zip([&go, &draughts]) {
            let r = stored_replay(&lib.stored(id).unwrap(), &lib.keys(id, usize::MAX).unwrap());
            assert_eq!((r.variant.as_str(), r.steps.len(), r.error.as_str()), (g.variant.as_str(), g.moves.len() + 1, ""), "{}", g.variant);
            let last = r.steps.last().unwrap();
            let st = bragd_games::replay(&r.variant, r.initial.as_deref(), &r.entries[..last.upto.unwrap()]).unwrap();
            assert_eq!(position_keys(&g.family, &[st.position])[0], *g.keys.last().unwrap(), "{}", g.variant);
        }
        let r = stored_replay(&lib.stored(1).unwrap(), &lib.keys(1, usize::MAX).unwrap());
        assert_eq!((r.title.as_str(), r.steps[1].label.as_str(), r.steps[3].label.as_str(), r.steps[1].comment.as_str()), ("? – ?", "1. e5", "3. pass", "Centre"));
        // A move that cannot be played ends the Game there.
        let mut keys = lib.keys(2, usize::MAX).unwrap();
        keys[1] ^= 1;
        let r = stored_replay(&lib.stored(2).unwrap(), &keys);
        assert_eq!(r.steps.len(), 2);
        assert!(r.error.contains("19-23"), "{}", r.error);
        // A xiangqi Game lists Red as its first Side, under Red.
        let xq = bragd_library::library::read_game(Format::Xiangqi, "[Game \"Chinese Chess\"]\n[Red \"Hu\"]\n[Black \"Xu\"]\n\n1. 炮二平五 马８进７ *".as_bytes());
        lib.add(&xq, "test", "xq").unwrap();
        assert_eq!((row_of(&lib, 3).white.as_str(), row_of(&lib, 3).black.as_str()), ("Hu", "Xu"));
        assert_eq!(sides("xiangqi")[0], "Red");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A Library Game replays with its Comments and NAGs where they stood.
    #[test]
    fn a_stored_game_replays_with_its_comments() {
        let d = std::env::temp_dir().join(format!("bragd-notes-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("opera.pgn");
        std::fs::write(&file, include_str!("../../../crates/bragd-library/tests/annotated.pgn")).unwrap();
        let mut lib = Library::open(&d.join("n.bragd")).unwrap();
        lib.import(&file, "mine", &|| false, &mut |_| {}).unwrap();
        let r = stored_replay(&lib.stored(1).unwrap(), &lib.keys(1, usize::MAX).unwrap());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(r.steps[0].comment, "Gespielt in der Oper.");
        assert_eq!((r.steps[4].label.as_str(), r.steps[4].comment.as_str()), ("2… d6?!", "Weiß hätte hier besser den Springer ziehen sollen."));
        assert_eq!(r.steps[7].comment, "Ein guter Zug.");
        assert_eq!(r.steps[2].comment, "");
    }

    #[test]
    fn a_slice_query_keeps_its_position_whole() {
        let q = slice::Query { players: vec!["Morphy".into()], position: Some(u64::MAX - 1), ..Default::default() };
        let mut v = query_out(&q);
        assert_eq!(v["position"], Value::String((u64::MAX - 1).to_string()));
        v["eco_from"] = Value::String(" ".into());
        assert_eq!(query_in(v).unwrap(), q);
        assert!(position_key("chess", "not a fen").is_err());
        assert_eq!(position_key("chess", pgn::START).unwrap(), "5060803636482931868");
    }

    /// A file of a Family that is off still opens, and says its Family is off.
    #[test]
    fn a_file_of_a_family_that_is_off_says_so() {
        let d = std::env::temp_dir().join(format!("bragd-off-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("one.sgf");
        std::fs::write(&p, "(;GM[1]SZ[9];B[ee];W[cc])").unwrap();
        let f = OpenFile::open(&p, &Config::default()).unwrap();
        assert!(!f.view(&Config::default()).family_off);
        let off = Config::parse("[families.family]\ngo = false\n").unwrap();
        let v = f.view(&off);
        assert_eq!((v.family.as_str(), v.family_off), ("go", true));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A name in a Foreign database's list has a summary too, over the Games read so far.
    #[test]
    fn a_foreign_databases_player_has_a_summary() {
        let d = std::env::temp_dir().join(format!("bragd-fplayer-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("two.pgn");
        let game = |w: &str, b: &str, r: &str| format!("[White \"{w}\"]\n[Black \"{b}\"]\n[WhiteElo \"2700\"]\n[Result \"{r}\"]\n\n1. e4 {r}\n\n");
        std::fs::write(&p, game("Kasparov, Garry", "Karpov, Anatoly", "1-0") + &game("Karpov, Anatoly", "Kasparov, Garry", "1/2-1/2") + &game("Kasparov, Garry 2", "X", "0-1")).unwrap();
        let f = OpenFile::open(&p, &Config::default()).unwrap();
        while !f.view(&Config::default()).done {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let s = f.player("Kasparov, Garry");
        assert_eq!(s.families.len(), 1);
        let c = &s.families[0];
        assert_eq!((c.family.as_str(), c.games, c.first_side.wins, c.second_side.draws), ("chess", 2, 1, 1));
        assert_eq!(c.openings_first[0].record.wins, 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn downloads_are_told_apart() {
        let helper = bragd_helper::folder().unwrap().join("sources").join("twic").join("twic1600g.zip");
        assert!(downloaded(&helper));
        assert!(!downloaded(Path::new("/nowhere/games.pgn")));
    }

    /// A Slice belongs to its Family, else its Variant's, else those its Library holds, which
    /// are scanned only then.
    #[test]
    fn a_slice_shows_under_the_families_it_can_hold() {
        let q = |family: Option<&str>, variant: Option<&str>| slice::Query { family: family.map(String::from), variant: variant.map(String::from), ..Default::default() };
        let never = || -> Vec<String> { panic!("no scan when the Slice names its Family") };
        assert_eq!(slice_families(&q(Some("go"), None), never), ["go"]);
        assert_eq!(slice_families(&q(None, Some("shogi")), never), ["shogi"]);
        assert_eq!(slice_families(&q(None, None), || vec!["chess".into()]), ["chess"]);
    }

    /// Issue 705: the sidebar's Slices are read without reading the Library's Games: the bytes
    /// this thread reads stay a small part of the file.
    /// It relies on SQLite's mmap being off: mmapped pages bypass read() and it would pass anyway.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_sidebar_lists_slices_without_reading_the_games() {
        let read = || -> u64 {
            let io = std::fs::read_to_string("/proc/thread-self/io").unwrap();
            io.lines().find_map(|l| l.strip_prefix("rchar: ")).unwrap().trim().parse().unwrap()
        };
        let d = std::env::temp_dir().join(format!("bragd-slices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut cfg = Config::default();
        cfg.knowledge.library = d.display().to_string();
        let p = d.join("main.bragd");
        std::fs::create_dir_all(&d).unwrap();
        let mut lib = Library::open(&p).unwrap();
        let firsts = ["a3", "a4", "b3", "b4", "c3", "c4", "d3", "d4", "e3", "e4", "f3", "f4", "g3", "g4", "h3", "h4", "Na3", "Nc3", "Nf3", "Nh3"];
        // Kept in the Games' rows, not in overflow pages a count need not read.
        let event = "x".repeat(900);
        for w in firsts {
            for b in ["a6", "a5", "b6", "b5", "c6", "c5", "d6", "d5", "e6", "e5", "f6", "f5", "g6", "g5", "h6", "h5", "Na6", "Nc6", "Nf6", "Nh6"] {
                let g = pgn::parse(&format!("[Event \"{event}\"]\n[Result \"*\"]\n\n1. {w} {b} *\n"));
                lib.add(&bragd_library::library::NewGame::from_chess(&g), "mine", &format!("{w}{b}")).unwrap();
            }
        }
        lib.save_slice("Mine", &slice::Query { family: Some("chess".into()), ..Default::default() }).unwrap();
        drop(lib);
        let size = std::fs::metadata(&p).unwrap().len();
        let before = read();
        let slices = all_slices(&cfg);
        let bytes = read() - before;
        assert_eq!(slices["chess"].len(), 1);
        assert!(bytes < size / 10, "read {bytes} bytes of a {size}-byte Library");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue 451: the page names a Library by path, and only one in the Library folder is
    /// opened, made or rewritten.
    #[test]
    fn only_a_library_in_the_library_folder_is_opened_for_the_page() {
        let d = std::env::temp_dir().join(format!("bragd-libat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (libs, elsewhere) = (d.join("libraries"), d.join("elsewhere"));
        std::fs::create_dir_all(&elsewhere).unwrap();
        let mut cfg = Config::default();
        cfg.knowledge.library = libs.display().to_string();
        // A new match Library may be named in the folder, which is then made.
        let first = libs.join("matches.bragd");
        assert_eq!(library_at(&cfg, &first.display().to_string(), true).unwrap(), libs.canonicalize().unwrap().join("matches.bragd"));
        let main = libs.join("main.bragd");
        Library::open(&main).unwrap();
        assert!(library_at(&cfg, &main.display().to_string(), false).is_ok());
        let refused = |p: &Path, new: bool| library_at(&cfg, &p.display().to_string(), new).is_err();
        // Not there yet, and not a new match Library: refused, and no file is made.
        assert!(refused(&libs.join("x.bragd"), false));
        assert!(!libs.join("x.bragd").exists());
        // Outside the folder, by name, by `..`, or by a link: refused, made or not.
        std::fs::write(elsewhere.join("other.bragd"), b"").unwrap();
        for p in [elsewhere.join("other.bragd"), elsewhere.join("new.bragd"), libs.join("../elsewhere/other.bragd"), libs.join("sub/x.bragd")] {
            assert!(refused(&p, false) && refused(&p, true), "{}", p.display());
        }
        assert!(!elsewhere.join("new.bragd").exists());
        // Another kind of file in the folder: refused.
        std::fs::write(libs.join("notes.sqlite"), b"").unwrap();
        assert!(refused(&libs.join("notes.sqlite"), false));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(elsewhere.join("other.bragd"), libs.join("link.bragd")).unwrap();
            assert!(refused(&libs.join("link.bragd"), false));
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
