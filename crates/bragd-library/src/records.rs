//! Game records of the Families whose files are read by their own rules crates, not as PGN:
//! Senet (`.senet`), the Royal Game of Ur (`.ur`), backgammon matches (`.mat`, and SGF with
//! `GM[6]`) and tafl (OpenTafl's `.otg`). Each game read is turned into
//! `bragd_games`' entries (`Stored::moves`), so a Library keeps it as Bragd keeps a Game it
//! played, and a replay plays it again from its start.

use std::io;

use bragd_gamefiles::chess::Format;

use crate::chess::Table;
use crate::library::NewGame;

/// The most actions of a backgammon match `read_at` keeps for all its games, about 100 MB of
/// them; the table lists the games up to there (`Limits::plies`).
pub const MATCH_ACTIONS: usize = 1_000_000;

/// Whether games of `format` are read here (`new_game`), not as PGN.
pub fn reads(format: Format) -> bool {
    matches!(format, Format::Senet | Format::Ur | Format::Backgammon | Format::Tafl)
}

/// Game `i` (from 0) of `t`, a table of a format read here (`reads`). A backgammon game is read
/// with its match: the match's header holds its length and tags, and the scores before it say
/// whether it is the Crawford game.
pub fn read_at(t: &Table, i: u32) -> io::Result<Read> {
    // A game longer than `text` reads is not read cut short (#767).
    t.short_enough(i)?;
    if t.format == Format::Backgammon {
        // Once for all the games: the whole match is read to read one, as many games as the
        // table lists (`MAX_GAMES`, `Table::plies` actions), each from its own bytes.
        let m = t.backgammon.get_or_init(|| {
            use bragd_gamefiles::backgammon::{self, MAX_GAMES};
            #[cfg(test)]
            tests::PARSED.lock().unwrap().push(t.path.clone());
            let file = crate::chess::games::open_regular(&t.path).map_err(|e| (e.kind(), e.to_string()))?;
            let (mut games, mut actions) = (vec![], 0usize);
            let mut m = backgammon::read(io::BufReader::new(file), |_, g: backgammon::Game| {
                actions = actions.saturating_add(g.actions.len());
                if games.len() >= MAX_GAMES || actions > t.plies {
                    return false;
                }
                games.push(g);
                true
            })
            .map_err(|e| (e.kind(), e.to_string()))?;
            m.games = games;
            Ok(Box::new(m))
        });
        let m = m.as_ref().map_err(|(kind, e)| io::Error::new(*kind, e.clone()))?;
        let g = m.games.get(i as usize).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such game"))?;
        return Ok(backgammon(m, g));
    }
    read(t.format, &t.text(i)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// A game read: as it goes into a Library, and why its record stops where it does.
pub struct Read {
    pub game: NewGame,
    pub stop: Option<Stop>,
}

/// Why a record was not read to its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The word the record has where its rules refuse it, or where it is not a turn at all.
    Word(String),
    /// The rules the record asks for, which Bragd does not play.
    Unsupported(String),
    /// The tag whose value cannot be used.
    Tag(String),
}

/// The header a backgammon Game keeps its match in: its length in points (0: money play), the
/// score before it (`2-4`, White's first) and `1` for the Crawford game.
pub const MATCH_LENGTH: &str = "MatchLength";
pub const SCORE: &str = "Score";
pub const CRAWFORD: &str = "CrawfordGame";

fn throws_stop(e: Option<bragd_gamefiles::senet::Error>) -> Option<Stop> {
    use bragd_gamefiles::senet::Error;
    match e? {
        Error::Unreadable { word, .. } | Error::Refused { word, .. } => Some(Stop::Word(word)),
        Error::Tag(t) => Some(Stop::Tag(t)),
        Error::Result | Error::TooLong => None,
    }
}

/// The game `text` (one game of a file of `format`, as `chess::scan` found it) as it goes into a
/// Library; `None` for a format read as PGN. A game read only in part keeps the turns before
/// the one that could not be read.
pub fn new_game(format: Format, text: &str) -> Option<NewGame> {
    read(format, text).map(|r| r.game)
}

/// `new_game`, with why the record stops where it does.
pub fn read(format: Format, text: &str) -> Option<Read> {
    let (variant, start, entries, tags, result, stop) = match format {
        Format::Senet => {
            let g = bragd_gamefiles::senet::parse(text);
            let start = (g.start != rules_senet::Position::starting()).then(|| g.start.to_picture());
            let entries = g.turns.iter().flat_map(|t| std::iter::once(t.throw.to_wire()).chain(t.chosen.map(|m| m.to_wire()))).collect();
            ("senet", start, entries, g.tags, g.result, throws_stop(g.error))
        }
        Format::Ur => {
            let g = bragd_gamefiles::ur::parse(text);
            let rules = g.start.rules();
            let variant = ["ur", "ur-masters", "ur-blitz", "ur-aseb"].into_iter().find(|k| bragd_games::ur_rules(k).is_some_and(|r| r.name == rules.name))?;
            let start = g.start.to_picture();
            let entries = g.turns.iter().flat_map(|t| std::iter::once(t.throw.to_wire()).chain(t.chosen.map(|m| m.to_wire(rules)))).collect();
            (variant, Some(start), entries, g.tags, g.result, throws_stop(g.error))
        }
        Format::Backgammon => {
            let m = bragd_gamefiles::backgammon::parse(text);
            return m.games.first().map(|g| backgammon(&m, g));
        }
        Format::Tafl => return Some(tafl(text)),
        _ => return None,
    };
    Some(played(variant, start, entries, tags, &result, stop))
}

/// Game `g` of match `m`, its match's tags and its score in its headers (`MATCH_LENGTH`).
fn backgammon(m: &bragd_gamefiles::backgammon::Match, g: &bragd_gamefiles::backgammon::Game) -> Read {
    use bragd_gamefiles::backgammon::{Error, Kind};
    use rules_backgammon::{Concession, Position, Side};
    let first = g.start.to_move();
    let entries = g
        .actions
        .iter()
        .flat_map(|a| match &a.kind {
            Kind::Move { roll, turn } => std::iter::once(roll.to_string()).chain(turn.as_ref().map(|t| t.to_string())).collect(),
            Kind::Double => vec!["double".into()],
            Kind::Take => vec!["take".into()],
            Kind::Drop => vec!["drop".into()],
            Kind::Resign(c) => vec![match c {
                Concession::Single => "resign",
                Concession::Gammon => "resign_gammon",
                Concession::Backgammon => "resign_backgammon",
            }
            .into()],
        })
        .collect();
    let mut tags = m.tags.clone();
    tags.extend([("White".into(), g.players[0].clone()), ("Black".into(), g.players[1].clone())]);
    tags.push((MATCH_LENGTH.into(), m.length.to_string()));
    tags.push((SCORE.into(), format!("{}-{}", g.score[0], g.score[1])));
    if g.crawford {
        tags.push((CRAWFORD.into(), "1".into()));
    }
    let stop = match g.error.as_ref().or(m.error.as_ref()) {
        Some(Error::Unreadable { word, .. } | Error::Refused { word, .. }) => Some(Stop::Word(word.clone())),
        Some(Error::Unsupported(what)) => Some(Stop::Unsupported(what.clone())),
        _ => None,
    };
    // Money play allows beavers; the Crawford game has no cube; a game from another array or set
    // up part way is a picture.
    let beavers = m.length == 0;
    let start = if g.start == Position::starting_with(first) { if first == Side::White { "white" } else { "black" }.to_string() } else { bragd_games::backgammon_setup(&g.start, g.cube, false) };
    let start = match (beavers, g.crawford) {
        (true, _) => Some(format!("{start} beavers")),
        (false, true) => Some(format!("{start} crawford")),
        (false, false) if start == "white" => None,
        (false, false) => Some(start),
    };
    played("backgammon", start, entries, tags, g.result(), stop)
}

/// A tafl game record, under the ruleset its rules tag describes; with none, its tags alone,
/// and why.
fn tafl(text: &str) -> Read {
    use bragd_gamefiles::tafl::Error;
    let g = bragd_gamefiles::tafl::parse(text);
    let tags = g
        .tags
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("result"))
        .map(|(k, v)| {
            let name = match k.to_ascii_lowercase().as_str() {
                "attackers" => "White".to_string(),
                "defenders" => "Black".to_string(),
                _ => k.chars().take(1).flat_map(char::to_uppercase).chain(k.chars().skip(1)).collect(),
            };
            (name, v.clone())
        })
        .collect();
    let stop = match &g.error {
        Some(Error::NoRules) => Some(Stop::Tag("rules".into())),
        Some(Error::Unsupported(what)) => Some(Stop::Unsupported(what.clone())),
        Some(Error::Unreadable { word, .. } | Error::Refused { word, .. } | Error::Captures { word, .. }) => Some(Stop::Word(word.clone())),
        _ => None,
    };
    let Some(rules) = g.full_rules() else {
        // A Variant `bragd_games` does not have: kept with its tags, replayed with no board.
        return Read { game: NewGame::played("tafl", "tafl", None, vec![], &[], tags, g.result()), stop };
    };
    // The Variant's own start under its own rules needs no initial position; any other is the
    // position, then where the record's rules differ from the Variant's.
    let own = rules_tafl::Rules::from_key(rules.key) == Some(rules);
    let start = g.start.filter(|p| !own || *p != rules.starting_position()).map(|p| bragd_games::tafl_setup(&p, &rules));
    let entries = g.plies.iter().map(|p| p.mv.to_wire()).collect();
    played(rules.key, start, entries, tags, g.result(), stop)
}

/// A played Senet or Ur Game (`variant`, from `initial` through `entries`, as `bragd_games`
/// keeps it) as a `.senet` or `.ur` file, with `tags` (`White`, `Black`, `Date`) and the result
/// its last position gives: what `read` reads back as the same Game. `None` for another Family,
/// or entries its rules refuse.
pub fn write(variant: &str, initial: Option<&str>, entries: &[String], tags: Vec<(String, String)>) -> Option<String> {
    let result = |w: Option<bool>| match w {
        Some(true) => "1-0".to_string(),
        Some(false) => "0-1".into(),
        None => "*".into(),
    };
    if variant == "senet" {
        use bragd_gamefiles::senet::{Game, Turn};
        use rules_senet::{Entry, Position, Side};
        let start = match initial {
            Some(p) => Position::from_picture(p)?,
            None => Position::starting(),
        };
        let mut game = rules_senet::Game::from_position(start.clone());
        let mut turns: Vec<Turn> = vec![];
        for e in entries {
            let side = game.position().to_move();
            game.play_wire(e).ok()?;
            match *game.entries().last()? {
                Entry::Throw(throw) => turns.push(Turn { side, throw, chosen: None, after: game.position().clone() }),
                Entry::Move(m) => {
                    let t = turns.last_mut()?;
                    (t.chosen, t.after) = (Some(m), game.position().clone());
                }
            }
        }
        let result = result(game.position().winner().map(|w| w == Side::White));
        return Some(bragd_gamefiles::senet::write(&Game { tags, start, turns, result, error: None }));
    }
    use bragd_gamefiles::ur::{Game, Turn};
    use rules_ur::{Entry, Side};
    let start = bragd_games::ur_game::<&str>(variant, initial, &[]).ok()?.position().clone();
    let mut game = rules_ur::Game::from_position(start.clone());
    let mut turns: Vec<Turn> = vec![];
    for e in entries {
        let side = game.position().to_move();
        game.play_wire(e).ok()?;
        match *game.entries().last()? {
            Entry::Throw(throw) => turns.push(Turn { side, throw, chosen: None, after: game.position().clone() }),
            Entry::Move(m) => {
                let t = turns.last_mut()?;
                (t.chosen, t.after) = (Some(m), game.position().clone());
            }
        }
    }
    let result = result(game.position().winner().map(|w| w == Side::White));
    Some(bragd_gamefiles::ur::write(&Game { tags, start, turns, result, error: None }))
}

/// A Game of `variant` from `start` (`None`: its usual one) through `entries`, as far as
/// `bragd_games` plays them, with each position's key; `stop`, else the first entry it refused.
fn played(variant: &str, start: Option<String>, entries: Vec<String>, mut headers: Vec<(String, String)>, result: &str, stop: Option<Stop>) -> Read {
    let family = bragd_games::variant(variant).map_or("", |v| v.family().key());
    let mut positions = vec![];
    for n in 0..=entries.len() {
        let Ok(st) = bragd_games::replay(variant, start.as_deref(), &entries[..n]) else { break };
        positions.push(st.position);
    }
    let moves = entries[..positions.len().saturating_sub(1)].to_vec();
    headers.push(("Result".into(), result.into()));
    let stop = stop.or_else(|| entries.get(moves.len()).map(|w| Stop::Word(w.clone())));
    Read { game: NewGame::played(family, variant, start, moves, &positions, headers, result), stop }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_file(name: &str) -> String {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src").join(name)).unwrap()
    }

    /// Every turn of the test files becomes entries `bragd_games` plays to the file's end.
    #[test]
    fn senet_and_ur_files_play_to_their_end() {
        for (name, format, variant) in [("senet-test/full.senet", Format::Senet, "senet"), ("ur-test/finkel.ur", Format::Ur, "ur"), ("ur-test/masters.ur", Format::Ur, "ur-masters"), ("ur-test/aseb.ur", Format::Ur, "ur-aseb")] {
            let text = test_file(name);
            let g = new_game(format, &text).unwrap();
            let turns = match format {
                Format::Senet => bragd_gamefiles::senet::parse(&text).turns.iter().map(|t| 1 + usize::from(t.chosen.is_some())).sum::<usize>(),
                _ => bragd_gamefiles::ur::parse(&text).turns.iter().map(|t| 1 + usize::from(t.chosen.is_some())).sum(),
            };
            assert!(turns > 10, "{name}");
            assert_eq!((g.family.as_str(), g.variant.as_str(), g.moves.len(), g.keys.len()), (format_family(format), variant, turns, turns), "{name}");
            assert!(bragd_games::replay(variant, g.start.as_deref(), &g.moves).is_ok(), "{name}");
            assert!(g.headers.iter().any(|(k, v)| k == "White" && (v == "Anna" || v == "Carl")), "{name}");
        }
        assert!(new_game(Format::Pgn, "1. e4 *").is_none());
        // A turn its rules refuse, and a tag that cannot be used, say so.
        let r = read(Format::Senet, "[Game \"Senet\"]\n\n1. 1: 4-5 2. 2: 1-30 *").unwrap();
        assert_eq!((r.game.moves.len(), r.stop), (2, Some(Stop::Word("1-30".into()))));
        let r = read(Format::Ur, "[Variant \"nine\"]\n\n1. 2: 0-2 *").unwrap();
        assert_eq!((r.game.moves.len(), r.stop), (0, Some(Stop::Tag("Variant".into()))));
    }

    /// The files `read_at` parsed a backgammon match of, once each time.
    pub(super) static PARSED: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

    /// A backgammon match file is read and parsed once for all its games, not once a game.
    #[test]
    fn a_match_file_is_parsed_once_for_all_its_games() {
        use crate::library::{Library, tests::Dir};
        let d = Dir::new("match-once");
        let games: String = (1..=50).map(|n| format!(" Game {n}\n Anna : 0                       Bram : 0\n  1) 31: 8/5 6/5                    42: 8/4 6/4\n      Wins 1 point\n\n")).collect();
        let file = d.0.join("long.mat");
        std::fs::write(&file, format!(" 0 point match\n\n{games}")).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let got = lib.import(&file, "club", &|| false, &mut |_| {}).unwrap();
        assert_eq!((got.read, got.skipped), (50, 0));
        assert_eq!(PARSED.lock().unwrap().iter().filter(|p| **p == file).count(), 1);
    }

    /// A match of more Games than are read of one says so: the table is cut at the last read
    /// (#775).
    #[test]
    fn a_match_of_too_many_games_is_listed_as_cut() {
        use bragd_gamefiles::backgammon::MAX_GAMES;
        let d = crate::library::tests::Dir::new("match-too-many");
        let games: String = (1..=MAX_GAMES + 1).map(|n| format!(" Game {n}\n Anna : 0                       Bram : 0\n  1) 31: 8/5 6/5                    42: 8/4 6/4\n\n")).collect();
        let file = d.0.join("many.mat");
        std::fs::write(&file, format!(" 0 point match\n\n{games}")).unwrap();
        let t = Table::open(&file).unwrap();
        while !t.progress().done {
            std::thread::yield_now();
        }
        assert_eq!((t.progress().games, t.progress().capped), (MAX_GAMES, true));
        assert!(read_at(&t, MAX_GAMES as u32 - 1).is_ok());
    }

    /// A match keeps at most `Limits::plies` actions in memory for all its games, and its table
    /// is cut at the same game (#775).
    #[test]
    fn a_match_keeps_its_actions_within_a_budget() {
        use crate::chess::games::Limits;
        let d = crate::library::tests::Dir::new("match-actions");
        let games: String = (1..=5).map(|n| format!(" Game {n}\n Anna : 0                       Bram : 0\n  1) 31: 8/5 6/5                    42: 8/4 6/4\n\n")).collect();
        let file = d.0.join("long.mat");
        std::fs::write(&file, format!(" 0 point match\n\n{games}")).unwrap();
        let t = Table::open_with(&file, Limits { plies: 5, ..Limits::default() }).unwrap();
        while !t.progress().done {
            std::thread::yield_now();
        }
        assert_eq!((t.progress().games, t.progress().capped), (2, true));
        assert!(read_at(&t, 1).is_ok());
        let m = t.backgammon.get().unwrap().as_ref().unwrap();
        assert_eq!((m.games.len(), m.games.iter().map(|g| g.actions.len()).sum::<usize>()), (2, 4));
    }

    /// A file imported into a Library is replayed there to its last turn, on its board.
    #[test]
    fn an_imported_file_replays_to_its_end() {
        use crate::library::{Library, tests::Dir};
        let d = Dir::new("records");
        // A backgammon turn is several stored words, one entry; the hypergammon game has a beaver.
        for (name, variant, entries) in [("senet-test/full.senet", "senet", None), ("ur-test/masters.ur", "ur-masters", None), ("backgammon-test/hypergammon.sgf", "backgammon", Some(16)), ("tafl-test/copenhagen-escape.otg", "hnefatafl", None)] {
            let mut lib = Library::open(&d.0.join(format!("{variant}.bragd"))).unwrap();
            let file = d.0.join(Path::new(name).file_name().unwrap());
            std::fs::write(&file, test_file(name)).unwrap();
            let got = lib.import(&file, "club", &|| false, &mut |_| {}).unwrap();
            assert_eq!((got.read, got.added), (1, 1), "{name}");
            let s = lib.stored(1).unwrap();
            let keys = lib.keys(1, usize::MAX).unwrap();
            let family = bragd_games::variant(variant).unwrap().family().key();
            assert_eq!((s.family.as_str(), s.variant.as_str()), (family, variant));
            let p = crate::replay::steps(&s, &keys).unwrap();
            let entries = entries.unwrap_or(s.moves.len());
            assert_eq!((p.variant.as_str(), p.steps.len(), p.entries.len()), (variant, entries + 1, entries), "{name}");
            if variant == "senet" {
                // A throw has its turn's number, the move made with it none: `1. 1:`, `4-5`.
                let labels: Vec<&str> = p.steps[1..5].iter().map(|s| s.1.as_str()).collect();
                assert_eq!(labels, ["1. 1:", "4-5", "2. 2:", "5-7"]);
            }
        }
    }

    /// Every game of the backgammon and tafl test files, read through its table, plays to its
    /// end in `bragd_games`, with its match's score; what cannot be played says why.
    #[test]
    fn backgammon_matches_and_tafl_records_play_to_their_end() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src");
        for (name, games) in [("backgammon-test/club.mat", 3), ("backgammon-test/club.sgf", 2), ("backgammon-test/hypergammon.sgf", 1), ("tafl-test/brandubh.otg", 1), ("tafl-test/copenhagen-escape.otg", 1)] {
            let t = Table::open(&src.join(name)).unwrap();
            while !t.progress().done {
                std::thread::yield_now();
            }
            assert_eq!(t.progress().games, games, "{name}");
            let text = std::fs::read_to_string(src.join(name)).unwrap();
            for i in 0..games as u32 {
                let r = read_at(&t, i).unwrap();
                let g = &r.game;
                let replayed = bragd_games::replay(&g.variant, g.start.as_deref(), &g.moves);
                assert!(replayed.is_ok() && g.keys.len() == g.moves.len(), "{name} {i}: {:?}", replayed.err());
                let header = |k: &str| g.headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
                if t.format == Format::Backgammon {
                    let m = bragd_gamefiles::backgammon::parse(&text);
                    let want = &m.games[i as usize];
                    assert_eq!((g.family.as_str(), header("White"), header(MATCH_LENGTH)), ("backgammon", Some(want.players[0].as_str()), Some(&*m.length.to_string())), "{name} {i}");
                    assert_eq!((header(SCORE), header(CRAWFORD).is_some()), (Some(&*format!("{}-{}", want.score[0], want.score[1])), want.crawford), "{name} {i}");
                    if r.stop.is_none() {
                        let entries: usize = want.actions.iter().map(|a| if matches!(a.kind, bragd_gamefiles::backgammon::Kind::Move { turn: Some(_), .. }) { 2 } else { 1 }).sum();
                        assert_eq!(g.moves.len(), entries, "{name} {i}");
                    }
                } else {
                    let want = bragd_gamefiles::tafl::parse(&text);
                    assert_eq!((g.family.as_str(), g.variant.as_str(), g.moves.len(), r.stop), ("tafl", want.rules.unwrap().key, want.plies.len(), None), "{name}");
                    assert_eq!(header("White"), want.tag("attackers"));
                }
            }
        }
        // The Crawford game of club.mat, and the SGF game that starts from a set-up position.
        let t = Table::open(&src.join("backgammon-test/club.mat")).unwrap();
        while !t.progress().done {
            std::thread::yield_now();
        }
        let crawford = read_at(&t, 1).unwrap().game;
        assert!(crawford.headers.iter().any(|(k, _)| k == CRAWFORD) && crawford.start.as_deref().is_some_and(|s| s.ends_with(" crawford")), "{:?}", crawford.start);
        let sgf = std::fs::read_to_string(src.join("backgammon-test/club.sgf")).unwrap();
        let second = &sgf[sgf.find("\n(;FF").unwrap() + 1..];
        let r = read(Format::Backgammon, second).unwrap();
        assert!(r.stop.is_none() && !r.game.moves.is_empty() && r.game.start.as_deref().is_some_and(|s| s.contains("cube:")), "{:?} {:?}", r.stop, r.game.start);
        // A nackgammon money game with a beaver: from its array, beavers allowed.
        let mat = "; [Variation \"NackGammon\"]\n 0 point match\n\n Game 1\n A : 0   B : 0\n  1) 31: 8/5 6/5                    42: 8/4 6/4\n  2)  Doubles => 2                     Beavers => 4\n  3)  Takes\n";
        let r = read(Format::Backgammon, mat).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (None, 8));
        assert!(r.game.start.as_deref().is_some_and(|s| s.ends_with(" beavers") && s.starts_with("B2,B2,")), "{:?}", r.game.start);
        // In a match, the same beaver is refused on replay.
        let r = read(Format::Backgammon, &mat.replace(" 0 point", " 5 point")).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (Some(Stop::Word("double".into())), 6));
        // OpenTafl's own brandubh, a weak king and a throne hostile to nobody, and its threefold
        // draw in place of brandubh's ban on repeating: under brandubh, with its rules after its
        // start.
        let otg = "[attackers:Anna]\n[rules:dim:7 ks:n cenhe: cenh: start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n\n1. b4-b6";
        let r = read(Format::Tafl, otg).unwrap();
        assert_eq!((r.stop, r.game.variant.as_str(), r.game.moves.len()), (None, "brandubh", 1));
        assert_eq!(r.game.start.as_deref(), Some("...X.../...X.../...O.../XXOKOXX/...O.../...X.../...X... ks:w cenhe: cenh: tfr:d"));
        // Rules no ruleset can be made to play: the record's tags, and what it asks for.
        let r = read(Format::Tafl, &otg.replace("ks:n", "ber:x")).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (Some(Stop::Unsupported("ber:x".into())), 0));
        // A berserk turn and a board of nineteen are played on their boards.
        let berserk = "[rules:dim:11 surf:n atkf:n kj:r ber:c tfr:l start:/11/4c6/11/4t6/4N6/5Kc4/c4t5/T10/5t4c/T1T7T/2t8/]\n\n1. Ne5^e3xe4 ca7^a9xa10 ca9=c9xc10 2. Kf6^f8xf7";
        let r = read(Format::Tafl, berserk).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (None, 4));
        assert!(r.game.start.as_deref().is_some_and(|s| s.contains(" ber:c") && s.contains(" kj:r") && s.ends_with(" atkf:n")), "{:?}", r.game.start);
        let alea = "[rules:dim:19 cor:a1,a2,b1,b2,a18,b18,a19,b19,r1,r2,s1,s2,r18,r19,s18,s19, start:/19/19/19/19/19/19/19/19/19/9K9/19/19/19/19/19/19/19/19/10t8/]\n\n1. k19-k11 j10-j18";
        let r = read(Format::Tafl, alea).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (None, 2));
        let state = bragd_games::replay(&r.game.variant, r.game.start.as_deref(), &r.game.moves).unwrap();
        assert_eq!((state.board.files, state.board.ranks), (19, 19));
        // A king strong only by the throne is played, and stored after the start.
        let r = read(Format::Tafl, &otg.replace("ks:n", "ks:c")).unwrap();
        assert_eq!((r.stop, r.game.moves.len()), (None, 1));
        assert!(r.game.start.as_deref().is_some_and(|s| s.ends_with(" ks:c cenhe: cenh: tfr:d")), "{:?}", r.game.start);
    }

    /// A Game played in Bragd, written as a file and read back, is the same Game: its Variant,
    /// start, every entry and its players.
    #[test]
    fn a_played_senet_or_ur_game_is_written_as_its_file_and_read_back_the_same() {
        for (name, format, variant) in [("senet-test/full.senet", Format::Senet, "senet"), ("ur-test/masters.ur", Format::Ur, "ur-masters"), ("ur-test/aseb.ur", Format::Ur, "ur-aseb")] {
            let played = new_game(format, &test_file(name)).unwrap();
            // Played to its end, and stopped after a throw whose move is not yet made.
            for cut in [0, 1] {
                let entries = played.moves[..played.moves.len() - cut].to_vec();
                let tags = vec![("White".to_string(), "Anna".to_string()), ("Black".into(), "Bragd's Bot".into()), ("Date".into(), "2026.12.23".into())];
                let text = write(variant, played.start.as_deref(), &entries, tags).unwrap();
                let back = new_game(format, &text).unwrap();
                assert_eq!((back.variant.as_str(), back.start.as_deref(), &back.moves), (variant, played.start.as_deref(), &entries), "{name}:\n{text}");
                let header = |k: &str| back.headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
                assert_eq!((header("White").as_deref(), header("Black").as_deref(), header("Date").as_deref()), (Some("Anna"), Some("Bragd's Bot"), Some("2026.12.23")), "{name}");
            }
        }
        // Entries the rules refuse, or another Family, write nothing.
        assert_eq!(write("senet", None, &["9-9".into()], vec![]), None);
        assert_eq!(write("chess", None, &[], vec![]), None);
    }

    fn format_family(f: Format) -> &'static str {
        if f == Format::Senet { "senet" } else { "ur" }
    }
}
