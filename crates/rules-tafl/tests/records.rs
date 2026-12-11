//! What reading a game record needs from the rules: a position from a picture that came from a
//! file, refused rather than panicking when it is not a board.

use rules_tafl::{Position, Side, Square};

#[test]
fn a_picture_from_a_file_is_a_position_or_nothing() {
    let p = Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOKOXX", "...O...", "...X...", "...X..."], Side::Attackers).unwrap();
    assert_eq!(p, Position::brandubh());
    let king = Square::parse("d4").unwrap();
    assert_eq!(p.king_square(), Some(king));
    // Not square, not a size played, a character that is no piece, two kings, no king.
    assert_eq!(Position::try_from_picture(&["...", "...", ".."], Side::Attackers), None);
    assert_eq!(Position::try_from_picture(&["..K..", ".....", ".....", ".....", "....."], Side::Attackers), None);
    assert_eq!(Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOKOXZ", "...O...", "...X...", "...X..."], Side::Attackers), None);
    assert_eq!(Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOKOXX", "...O...", "...X...", "...K..."], Side::Attackers), None);
    assert_eq!(Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOOOXX", "...O...", "...X...", "...X..."], Side::Attackers), None);
    assert_eq!(Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOKOXX", "...O...", "...X...", "...Xé.."], Side::Attackers), None);
    // The side to move is the caller's.
    assert_eq!(
        Position::try_from_picture(&["...X...", "...X...", "...O...", "XXOKOXX", "...O...", "...X...", "...X..."], Side::Defenders).unwrap().to_move(),
        Side::Defenders
    );
}
