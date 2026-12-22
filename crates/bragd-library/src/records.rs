//! Game records of the Families whose files are read by their own rules crates, not as PGN:
//! Senet (`.senet`) and the Royal Game of Ur (`.ur`). Each game read is turned into
//! `bragd_games`' entries (`Stored::moves`), so a Library keeps it as Bragd keeps a Game it
//! played, and a replay plays it again from its start.

use bragd_gamefiles::chess::Format;

use crate::library::NewGame;

/// Whether games of `format` are read here (`new_game`), not as PGN.
pub fn reads(format: Format) -> bool {
    matches!(format, Format::Senet | Format::Ur)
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
        _ => return None,
    };
    Some(Read { game: played(variant, start, entries, tags, &result), stop })
}

/// A Game of `variant` from `start` (`None`: its usual one) through `entries`, as far as
/// `bragd_games` plays them, with each position's key.
fn played(variant: &str, start: Option<String>, entries: Vec<String>, mut headers: Vec<(String, String)>, result: &str) -> NewGame {
    let family = bragd_games::variant(variant).map_or("", |v| v.family().key());
    let mut positions = vec![];
    for n in 0..=entries.len() {
        let Ok(st) = bragd_games::replay(variant, start.as_deref(), &entries[..n]) else { break };
        positions.push(st.position);
    }
    let moves = entries[..positions.len().saturating_sub(1)].to_vec();
    headers.push(("Result".into(), result.into()));
    NewGame::played(family, variant, start, moves, &positions, headers, result)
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

    /// A file imported into a Library is replayed there to its last turn, on its board.
    #[test]
    fn an_imported_file_replays_to_its_end() {
        use crate::library::{Library, tests::Dir};
        let d = Dir::new("records");
        for (name, variant) in [("senet-test/full.senet", "senet"), ("ur-test/masters.ur", "ur-masters")] {
            let mut lib = Library::open(&d.0.join(format!("{variant}.bragd"))).unwrap();
            let file = d.0.join(Path::new(name).file_name().unwrap());
            std::fs::write(&file, test_file(name)).unwrap();
            let got = lib.import(&file, "club", &|| false, &mut |_| {}).unwrap();
            assert_eq!((got.read, got.added), (1, 1), "{name}");
            let s = lib.stored(1).unwrap();
            let keys = lib.keys(1, usize::MAX).unwrap();
            assert_eq!((s.family.as_str(), s.variant.as_str()), (variant.split('-').next().unwrap(), variant));
            let p = crate::replay::steps(&s, &keys).unwrap();
            assert_eq!((p.variant.as_str(), p.steps.len(), p.entries.len()), (variant, s.moves.len() + 1, s.moves.len()), "{name}");
            if variant == "senet" {
                // A throw has its turn's number, the move made with it none: `1. 1:`, `4-5`.
                let labels: Vec<&str> = p.steps[1..5].iter().map(|s| s.1.as_str()).collect();
                assert_eq!(labels, ["1. 1:", "4-5", "2. 2:", "5-7"]);
            }
        }
    }

    fn format_family(f: Format) -> &'static str {
        if f == Format::Senet { "senet" } else { "ur" }
    }
}
