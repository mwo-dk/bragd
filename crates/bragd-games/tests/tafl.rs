use bragd_games::{Awaiting, GameError, HighlightKind, apply, replay, start_position};

const HNEFATAFL: &[&str] = &["d1d4", "f4f3", "a4b4", "e5e2"];

/// A short legal game in each Variant.
const GAMES: &[(&str, &[&str])] = &[
    ("hnefatafl", HNEFATAFL),
    ("hnefatafl-fetlar", HNEFATAFL),
    ("tablut", &["d1d4", "e3c3", "a6c6", "c3c4"]),
    ("brandubh", &["a4a2", "c4c2", "d2e2", "e4e3"]),
];

#[test]
fn a_short_game_replays_in_every_tafl_variant() {
    for (key, moves) in GAMES {
        let state = replay(key, None, moves).unwrap_or_else(|e| panic!("{key}: {e}"));
        assert_eq!(state.history, *moves, "{key}");
        assert_eq!(state.awaiting, Awaiting::Move, "{key}");
        assert_eq!(state.to_move.unwrap().name, "Attackers", "{key}");
        assert!(state.outcome.is_none(), "{key}");
    }
}

#[test]
fn an_illegal_move_is_refused_with_its_index() {
    for (key, moves) in GAMES {
        // The same move again: its piece has gone, and it is the defenders' turn.
        let err = apply(key, None, &moves[..1], moves[0]).unwrap_err();
        assert!(matches!(err, GameError::Refused { index: 1, .. }), "{key}: {err:?}");
    }
}

#[test]
fn brandubh_draws_its_pieces_throne_and_corners() {
    let state = replay("brandubh", None, &["a4a2"]).unwrap();
    assert_eq!(state.board.pieces.len(), 13);
    let king = state.board.pieces.iter().find(|p| p.sprite == "tafl-dK").unwrap();
    assert_eq!((king.x, king.y, king.square.as_str()), (3, 3, "d4"));
    let marked: Vec<_> = state
        .board
        .highlights
        .iter()
        .filter(|h| h.kind == HighlightKind::Marked)
        .map(|h| (h.x, h.y))
        .collect();
    assert_eq!(marked.len(), 5);
    assert!(marked.contains(&(3, 3)) && marked.contains(&(6, 6)) && marked.contains(&(0, 0)));
    assert_eq!(state.to_move.unwrap().name, "Defenders");
}

#[test]
fn a_picture_start_is_honoured_and_a_bad_one_refused() {
    let start = start_position("brandubh").unwrap();
    assert_eq!(start, "...X.../...X.../...O.../XXOKOXX/...O.../...X.../...X...");
    // A king already in the corner it is trying to reach.
    let escaped = replay::<&str>("brandubh", Some("K....../......./......./......X/......./......./......."), &[]);
    assert!(escaped.is_ok(), "{escaped:?}");
    for bad in ["...", "X....../......./......./......./......./......./.......", "Z......"] {
        assert!(
            matches!(replay::<&str>("brandubh", Some(bad), &[]), Err(GameError::BadPosition { .. })),
            "{bad}"
        );
    }
}

/// The words after a picture change the rules a record is played by: with `ks:w` the king is
/// taken by two attackers, as Bragd's brandubh never takes him; with `atkf:n` the defenders move
/// first. A word that is no rule is refused.
#[test]
fn a_records_rules_after_its_picture_are_played() {
    let board = "......./..X..../XK...../......./......./......O/.......";
    let plain = replay("brandubh", Some(board), &["c6c5"]).unwrap();
    assert!(plain.outcome.is_none());
    let weak = replay("brandubh", Some(&format!("{board} ks:w")), &["c6c5"]).unwrap();
    assert!(weak.outcome.is_some(), "a weak king taken by two");
    let defenders = format!("{board} atkf:n");
    assert!(replay("brandubh", Some(&defenders), &["c6c5"]).is_err());
    let state = replay("brandubh", Some(&defenders), &["g2g3"]).unwrap();
    assert_eq!(state.to_move.unwrap().name, "Attackers");
    for bad in ["ks:x", "zz:y", "ks"] {
        assert!(matches!(replay::<&str>("brandubh", Some(&format!("{board} {bad}")), &[]), Err(GameError::BadPosition { .. })), "{bad}");
    }
    // The words read back from a set-up: only where the rules differ.
    let mut rules = rules_tafl::Rules::from(rules_tafl::BRANDUBH);
    assert!(rules.set_otn("ks", "w"));
    let position = rules_tafl::BRANDUBH.starting_position();
    assert_eq!(bragd_games::tafl_setup(&position, &rules), format!("{} ks:w", start_position("brandubh").unwrap()));
    assert_eq!(bragd_games::tafl_setup(&position, &rules_tafl::Rules::from(rules_tafl::BRANDUBH)), start_position("brandubh").unwrap());
}

/// `ks:c` after the picture: two attackers take a king on c3, away from the throne, as Bragd's
/// brandubh, whose king is strong everywhere, does not.
#[test]
fn a_king_strong_only_by_the_throne_is_taken_by_two_away_from_it() {
    let board = "......./......./......./......./.XK...X/......./....O..";
    assert!(replay("brandubh", Some(board), &["g3d3"]).unwrap().outcome.is_none());
    let state = replay("brandubh", Some(&format!("{board} ks:c")), &["g3d3"]).unwrap();
    assert_eq!(state.outcome.map(|o| o.result), Some("1-0".to_string()));
}

/// Fortresses after the picture (`afor:`) are marked on the board with the throne and corners,
/// and a board with no corners (`cor:`) marks none.
#[test]
fn fortresses_are_marked_on_the_board() {
    let start = start_position("tablut").unwrap();
    let marked = |text: &str| {
        let mut cells: Vec<(u8, u8)> = replay::<&str>("tablut", Some(text), &[]).unwrap().board.highlights.iter().map(|h| (h.x, h.y)).collect();
        cells.sort();
        cells
    };
    assert_eq!(marked(&start), [(0, 0), (0, 8), (4, 4), (8, 0), (8, 8)]);
    assert_eq!(marked(&format!("{start} cor: afor:a4,a5,")), [(0, 3), (0, 4), (4, 4)]);
}

/// A game set up on a board of another size is drawn on that board: a 13×13 picture under the
/// Fetlar Variant has thirteen files and ranks, its throne on g7 and its corners on m13.
#[test]
fn a_larger_board_from_its_picture() {
    let mut rows = vec![".".repeat(13); 13];
    rows[6].replace_range(6..7, "K");
    rows[12].replace_range(3..4, "X");
    let picture = rows.join("/");
    let state = replay("hnefatafl-fetlar", Some(&picture), &["d1d2"]).unwrap();
    assert_eq!((state.board.files, state.board.ranks, state.board.cells.len()), (13, 13, 169));
    let marked: Vec<_> = state.board.highlights.iter().filter(|h| h.kind == HighlightKind::Marked).map(|h| (h.x, h.y)).collect();
    assert!(marked.contains(&(6, 6)) && marked.contains(&(12, 12)));
    assert!(replay("hnefatafl-fetlar", Some(&rows[..12].join("/")), &[] as &[&str]).is_err(), "twelve rows of thirteen");
}

/// A berserk turn: the knight jumps the attacker on e4 and takes him, the commander jumps a8 and
/// takes a10 against the corner, and moves again (OpenTafl's JumpCaptureBerserkerTest). The
/// attackers stay to move between, and each piece has its own sprite.
#[test]
fn a_berserk_turn_with_knights_and_commanders() {
    let picture = "..X......../O.O.......O/.....X....c/O........../c....X...../.....Kc..../....N....../....X....../.........../....c....../...........";
    let setup = format!("{picture} surf:n kj:r ber:c atkf:n");
    let state = replay("hnefatafl-fetlar", Some(&setup), &["e5e3", "a7a9"]).unwrap();
    assert_eq!(state.to_move.unwrap().name, "Attackers");
    assert_eq!(state.moves.iter().map(|m| m.wire.as_str()).collect::<Vec<_>>(), ["a9c9"]);
    let sprites: Vec<&str> = state.board.pieces.iter().map(|p| p.sprite.as_str()).collect();
    assert!(sprites.contains(&"tafl-dN") && sprites.contains(&"tafl-aC"));
    let after = replay("hnefatafl-fetlar", Some(&setup), &["e5e3", "a7a9", "a9c9"]).unwrap();
    assert_eq!(after.to_move.unwrap().name, "Defenders");
}
