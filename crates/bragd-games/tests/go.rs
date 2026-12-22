use bragd_games::{Awaiting, GameError, HighlightKind, apply, dead_stones, replay, start_position};

#[test]
fn go_9_plays_passes_and_is_counted() {
    let mut entries = vec!["e5", "c3", "pass", "pass"];
    let scoring = replay("go-9", None, &entries).unwrap();
    assert!(
        scoring.outcome.is_none(),
        "two passes stop play but count nothing yet"
    );
    assert!(scoring.moves.iter().any(|m| m.wire == "dead:"));
    assert!(!scoring.moves.iter().any(|m| m.wire == "pass"));

    entries.extend(["dead:", "accept"]);
    let over = replay("go-9", None, &entries).unwrap();
    let outcome = over.outcome.unwrap();
    assert_eq!(outcome.reason, "counted");
    // One stone each on an otherwise empty board: White wins by the komi.
    assert_eq!(outcome.result, "W+7.5");
    assert_eq!(outcome.winner.unwrap().name, "White");
    assert_eq!(over.awaiting, Awaiting::Nothing);
    assert!(over.moves.is_empty());
}

#[test]
fn go_13_and_go_19_replay_a_short_game() {
    for (key, size, game) in [
        ("go-13", 13, ["d4", "k10", "d10", "k4"]),
        ("go-19", 19, ["d4", "q16", "q4", "d16"]),
    ] {
        let state = replay(key, None, &game).unwrap();
        assert_eq!(state.board.pieces.len(), 4, "{key}");
        assert_eq!((state.board.files, state.board.ranks), (size, size));
        assert_eq!(state.to_move.unwrap().name, "Black", "{key}");
        assert_eq!(state.history, game);
    }
}

#[test]
fn a_capture_takes_the_stone_off() {
    // White's c3 is surrounded on all four sides.
    let state = replay("go-9", None, &["b3", "c3", "d3", "a1", "c2", "a2", "c4"]).unwrap();
    assert!(!state.board.pieces.iter().any(|p| p.square == "c3"));
}

#[test]
fn an_illegal_move_is_refused_with_its_index() {
    let err = apply("go-9", None, &["e5"], "e5").unwrap_err();
    assert!(
        matches!(err, GameError::Refused { index: 1, .. }),
        "{err:?}"
    );
    let err = apply("go-9", None, &["e5"], "z99").unwrap_err();
    assert!(
        matches!(err, GameError::Refused { index: 1, .. }),
        "{err:?}"
    );
    let err = apply("go-9", None, &["e5"], "accept").unwrap_err();
    assert!(
        matches!(err, GameError::Refused { index: 1, .. }),
        "{err:?}"
    );
}

#[test]
fn the_board_is_intersections_with_star_points() {
    let state = replay("go-19", None, &["d4"]).unwrap();
    let json = serde_json::to_value(&state).unwrap();
    assert_eq!(json["board"]["geometry"], "intersections");
    let stars = state
        .board
        .highlights
        .iter()
        .filter(|h| h.kind == HighlightKind::Marked)
        .count();
    assert_eq!(stars, 9);
    let stone = &state.board.pieces[0];
    assert_eq!((stone.x, stone.y, stone.sprite.as_str()), (3, 3, "go-b"));
    let nine = replay::<&str>("go-9", None, &[]).unwrap();
    assert_eq!(nine.board.highlights.len(), 5);
}

#[test]
fn a_picture_round_trips_and_a_bad_one_is_refused() {
    let state = replay("go-9", None, &["e5"]).unwrap();
    let again = replay::<&str>("go-9", Some(&state.position), &[]).unwrap();
    assert_eq!(again.board.pieces, state.board.pieces);
    assert_eq!(again.to_move.unwrap().name, "White");
    assert!(start_position("go-9").unwrap().ends_with(" b"));
    assert!(matches!(
        replay::<&str>("go-9", Some("XO/OX b"), &[]),
        Err(GameError::BadPosition { .. })
    ));
}

/// The stones marked dead on the board become the one spelling a record keeps, whatever order
/// they were picked in.
#[test]
fn dead_stones_are_written_in_one_spelling() {
    assert_eq!(dead_stones(&["q16", "b5", "q16"]).unwrap(), "dead:b5,q16");
    assert_eq!(dead_stones::<&str>(&[]).unwrap(), "dead:", "none dead");
    assert!(matches!(dead_stones(&["z99x"]), Err(GameError::BadPosition { .. })));
}

#[test]
fn handicap_stones_stand_on_the_star_points_and_white_moves_first() {
    use bragd_games::go_handicap;
    assert_eq!(go_handicap("go-19", 0).unwrap(), None, "an even game starts empty");
    // One stone: Black moves first, with half a point of komi and no stones.
    let one = go_handicap("go-19", 1).unwrap().unwrap();
    let s = replay("go-19", Some(&one), &[] as &[&str]).unwrap();
    assert_eq!(s.to_move.unwrap().name, "Black");
    assert!(s.board.pieces.is_empty());
    for (key, n, points) in [
        ("go-19", 2, vec!["d4", "q16"]),
        ("go-19", 5, vec!["d4", "q16", "q4", "d16", "k10"]),
        ("go-19", 9, vec!["d4", "q16", "q4", "d16", "k10", "d10", "q10", "k4", "k16"]),
        ("go-13", 4, vec!["d4", "k10", "k4", "d10"]),
        ("go-9", 3, vec!["c3", "g7", "g3"]),
    ] {
        let text = go_handicap(key, n).unwrap().unwrap();
        let s = replay(key, Some(&text), &[] as &[&str]).unwrap();
        assert_eq!(s.to_move.unwrap().name, "White", "{key} {n}");
        let mut on: Vec<&str> = s.board.pieces.iter().map(|p| p.square.as_str()).collect();
        let mut want = points.clone();
        on.sort();
        want.sort();
        assert_eq!(on, want, "{key} {n}");
        assert!(text.ends_with(" w 1"), "half a point of komi: {text}");
    }
    assert!(go_handicap("go-19", 10).is_err());
    assert!(go_handicap("chess", 2).is_err());
}
