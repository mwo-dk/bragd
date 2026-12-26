//! Playing on from a chess position given as a FEN, without a [`Game`](crate::Game): its legal
//! moves, a move played, a line written out as a new PGN game, and a reviewed game written out
//! with its marks, evaluations and the engine's lines. For a host that turns an engine's line
//! (UCI moves) into SAN and positions, and saves what was played or found.

use bragd_gamefiles::chess::pgn;
use rules_chess::{CastlingNotation, Color, Move, Position, Role};

/// A move played from a position.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// In English SAN (`Nf3`), and in UCI with castling as the king's own move (`e1g1`).
    pub san: String,
    pub uci: String,
    /// The position after it, in FEN.
    pub fen: String,
    /// The squares it moves from and to as the eye sees them (a1 = 0, h8 = 63): a castle goes
    /// to the king's square.
    pub from: u8,
    pub to: u8,
    /// White's move (else Black's), and its move number.
    pub white: bool,
    pub number: u32,
    /// The piece a pawn becomes: `q`, `r`, `b` or `n`.
    pub promotion: Option<char>,
}

fn played(b: &Position, m: Move) -> Played {
    let promotion = m.promotion_role().map(|r| match r {
        Role::Knight => 'n',
        Role::Bishop => 'b',
        Role::Rook => 'r',
        _ => 'q',
    });
    Played {
        san: pgn::san(b, m),
        uci: m.to_uci(CastlingNotation::KingDestination),
        fen: pgn::fen(&b.make_move(m)),
        from: m.from().index(),
        to: crate::game::shown_to(m),
        white: b.side_to_move() == Color::White,
        number: b.fullmove_number(),
        promotion,
    }
}

/// Every legal move from the position `fen`, by the square they leave, then the one they reach.
/// Empty when `fen` is no position, or the game is over.
pub fn moves(fen: &str) -> Vec<Played> {
    let Some(b) = pgn::board(&pgn::full_fen(fen)) else { return vec![] };
    let mut out: Vec<Played> = b.legal_moves().as_slice().iter().map(|&m| played(&b, m)).collect();
    out.sort_by_key(|p| (p.from, p.to, p.promotion.map(|c| "qrbn".find(c))));
    out
}

/// The move `uci` (`e2e4`, `e7e8q`, castling as `e1g1` or as the king onto its rook) played on
/// the position `fen`; None when it is no legal move there.
pub fn play(fen: &str, uci: &str) -> Option<Played> {
    let b = pgn::board(&pgn::full_fen(fen))?;
    let uci = uci.to_ascii_lowercase();
    let m = b.legal_moves().as_slice().iter().copied().find(|m| m.to_uci(CastlingNotation::KingDestination) == uci || m.to_uci(CastlingNotation::KingTakesRook) == uci)?;
    Some(played(&b, m))
}

/// The moves `sans` played from `start`, as movetext words: numbers (`1.`, `1...` for a first
/// move by Black) and the moves.
fn line_words(start: &str, sans: &[String]) -> Vec<String> {
    let mut words = vec![];
    let mut b = pgn::board(start);
    for (i, san) in sans.iter().enumerate() {
        if let Some(board) = &b {
            let n = board.fullmove_number();
            if board.side_to_move() == Color::White {
                words.push(format!("{n}."));
            } else if i == 0 {
                words.push(format!("{n}..."));
            }
            b = pgn::san_move(board, san).map(|m| board.make_move(m));
        }
        words.push(san.clone());
    }
    words
}

/// A line as a PGN game: `tags` (the game's; its result made `*`, `SetUp` and `FEN` when it
/// does not start from the start position, the Seven Tag Roster filled in), then `sans` played
/// from `start`.
pub fn line_pgn(tags: &[(String, String)], start: &str, sans: &[String]) -> String {
    let start = pgn::full_fen(start);
    let mut tags: Vec<(String, String)> = tags.iter().filter(|(k, _)| !["Result", "SetUp", "FEN", "PlyCount"].iter().any(|t| t.eq_ignore_ascii_case(k))).cloned().collect();
    for (k, v) in [("Event", "?"), ("Site", "?"), ("Date", "????.??.??"), ("Round", "?"), ("White", "?"), ("Black", "?")] {
        if !tags.iter().any(|(n, _)| n.eq_ignore_ascii_case(k)) {
            tags.push((k.into(), v.into()));
        }
    }
    tags.push(("Result".into(), "*".into()));
    if start != pgn::START {
        tags.push(("SetUp".into(), "1".into()));
        tags.push(("FEN".into(), start.clone()));
    }
    let mut words = line_words(&start, sans);
    words.push("*".into());
    let mut out = crate::game::tag_text(&tags);
    crate::game::wrap(&mut out, words);
    out
}

/// What a review says about one move of a game: its node, the mark to add as a NAG (`$4`), its
/// evaluation as `[%eval]` writes it (`0.35`, `-1.20`, `#3`, `#-2`), and the engine's line from
/// the position before it, in SAN, written as a variation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub node: u32,
    pub nag: Option<u8>,
    pub eval: Option<String>,
    pub line: Vec<String>,
}

/// The game `game` written out as PGN with a review in it: its tags with `Annotator` set to
/// `annotator`, its moves, variations and comments as they are, and on each move with a note
/// its mark (unless the move already has a move NAG, `$1` to `$6`), its `[%eval]` and the
/// engine's line as a variation.
pub fn annotated_pgn(game: &pgn::Game, annotator: &str, notes: &[Note]) -> String {
    let mut tags: Vec<(String, String)> = game.tags.iter().filter(|(k, _)| !k.eq_ignore_ascii_case("Annotator")).cloned().collect();
    tags.push(("Annotator".into(), annotator.into()));
    let by_node: std::collections::HashMap<u32, &Note> = notes.iter().map(|n| (n.node, n)).collect();
    crate::game::write_pgn(game, &tags, |node, word, words| {
        let Some(note) = by_node.get(&node) else { return };
        let n = &game.nodes[node as usize];
        if let Some(m) = note.nag
            && !n.nags.iter().any(|x| (1..=6).contains(x))
        {
            word.push_str(&format!(" ${m}"));
        }
        if let Some(e) = &note.eval {
            words.push(format!("{{[%eval {e}]}}"));
        }
        if !note.line.is_empty() {
            let before = n.parent.and_then(|q| game.nodes[q as usize].fen.clone()).unwrap_or_else(|| game.start.clone());
            let line = line_words(&pgn::full_fen(&before), &note.line);
            words.push(format!("({})", line.join(" ")));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_and_promotions() {
        assert_eq!(moves(pgn::START).len(), 20);
        let e4 = play(pgn::START, "e2e4").unwrap();
        assert_eq!((e4.san.as_str(), e4.from, e4.to, e4.white, e4.number), ("e4", 12, 28, true, 1));
        assert!(play(pgn::START, "e2e5").is_none());
        // A pawn on the seventh: four moves to one square, one for each piece.
        let fen = "8/P6k/8/8/8/8/8/K7 w - - 0 1";
        let to_a8: String = moves(fen).into_iter().filter(|m| m.to == 56).map(|m| m.promotion.unwrap()).collect();
        assert_eq!(to_a8, "qrbn");
        assert_eq!(play(fen, "a7a8n").unwrap().san, "a8=N");
        // Castling as the king's move, and as the king onto its rook.
        let c = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        assert_eq!(play(c, "e1g1").unwrap().san, "O-O");
        assert_eq!(play(c, "e1a1").unwrap().san, "O-O-O");
        assert_eq!((play(c, "e1g1").unwrap().to, play(c, "e1a1").unwrap().to), (6, 2));
        assert!(moves("nonsense").is_empty());
    }

    #[test]
    fn a_line_break_in_a_tag_forges_no_moves() {
        let tags = vec![("White".to_string(), "Smith\n\n1. a4 *".to_string()), ("Black".to_string(), "Jones".to_string())];
        let g = pgn::parse(&line_pgn(&tags, pgn::START, &["e4".to_string()]));
        assert_eq!(g.main_line().len(), 1);
        assert_eq!(g.nodes[g.main_line()[0] as usize].san, "e4");
        assert_eq!(g.tag("White"), Some("Smith  1. a4 *"));
        assert_eq!(g.tag("Black"), Some("Jones"));
    }

    #[test]
    fn a_line_as_pgn() {
        let tags = vec![("White".to_string(), "Morphy \"Paul\"".to_string()), ("Result".to_string(), "1-0".to_string())];
        let sans: Vec<String> = ["e4", "e5", "Nf3"].map(String::from).to_vec();
        let text = line_pgn(&tags, pgn::START, &sans);
        assert!(text.contains("[White \"Morphy \\\"Paul\\\"\"]") && text.contains("[Result \"*\"]") && !text.contains("FEN"), "{text}");
        assert!(text.ends_with("\n\n1. e4 e5 2. Nf3 *\n"), "{text}");
        let g = pgn::parse(&text);
        assert_eq!(g.main_line().len(), 3);
        assert_eq!(g.tags.iter().find(|(k, _)| k == "White").map(|(_, v)| v.as_str()), Some("Morphy \"Paul\""));
        // From Black's move in a set-up position.
        let fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let text = line_pgn(&[], fen, &["c5".to_string()]);
        assert!(text.contains("[FEN \"") && text.contains("1... c5 *"), "{text}");
        assert!(pgn::parse(&text).nodes[0].fen.is_some());
    }

    #[test]
    fn a_review_written_into_the_game() {
        let g = pgn::parse("[White \"A\"]\n[Annotator \"Old\"]\n\n1. e4 e5 2. Qh5 $1 {bold} Nc6 3. Bc4 Nf6 4. Qxf7# 1-0\n");
        let line = |n: u32| g.main_line()[n as usize];
        let notes = [
            Note { node: line(0), eval: Some("0.30".into()), ..Default::default() },
            // A mark on a move that has its own NAG is not added.
            Note { node: line(2), nag: Some(6), eval: Some("0.10".into()), ..Default::default() },
            Note { node: line(5), nag: Some(4), eval: Some("#1".into()), line: vec!["g6".into(), "Qf3".into()] },
        ];
        let text = annotated_pgn(&g, "Engine 1", &notes);
        assert!(text.lines().all(|l| l.len() < 80), "{text}");
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains("[Annotator \"Engine 1\"]") && !text.contains("Old"), "{text}");
        assert!(flat.contains("1. e4 {[%eval 0.30]} e5"), "{text}");
        assert!(flat.contains("2. Qh5 $1 {[%eval 0.10]} {bold}") && !text.contains("$6"), "{text}");
        assert!(flat.contains("Nf6 $4 {[%eval #1]} (3... g6 4. Qf3) 4. Qxf7# 1-0"), "{text}");
        let back = pgn::parse(&text);
        assert_eq!(back.main_line().len(), 7, "{text}");
        assert_eq!(back.nodes[back.main_line()[5] as usize].nags, [4]);
    }
}
