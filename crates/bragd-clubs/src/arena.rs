//! An arena's score: 2 for a win, 1 for a draw and 0 for a loss, with streaks. After two wins in
//! a row a player is on a streak, and each further win counts double, 4, until a Game is not
//! won. A forfeit win is worth 2, never doubled, and neither starts nor ends a streak; a forfeit
//! loss ends it. Points are in halves, as a Tournament's are.
//!
//! An arena's record is a Tournament whose every Round is one Game, in the order the Games
//! were paired; a player has one Game at a time, so their own Games are in the order played.

use crate::tournament::{Game, Outcome};

/// A player's arena score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    /// In halves: a win is 4.
    pub points: u32,
    /// Won the last two Games or more: the next win counts double.
    pub streak: bool,
    /// Games with a result.
    pub games: u32,
}

/// Each of `players` players' score from `games`, in the order they were paired. A Game with
/// no result yet counts for nothing.
pub fn scores(players: usize, games: &[Game]) -> Vec<Score> {
    let _ = (players, games);
    unimplemented!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(white: usize, black: usize, result: Option<Outcome>) -> Game {
        Game { white, black, result, handicap: 0, playoff: None }
    }

    #[test]
    fn a_win_is_two_a_draw_one_and_a_loss_nothing() {
        let s = scores(3, &[g(0, 1, Some(Outcome::White)), g(1, 2, Some(Outcome::Draw)), g(2, 0, None)]);
        assert_eq!(s.iter().map(|s| s.points).collect::<Vec<_>>(), [4, 2, 2]);
        assert_eq!(s.iter().map(|s| s.games).collect::<Vec<_>>(), [1, 2, 1]);
    }

    #[test]
    fn after_two_wins_each_win_counts_double_until_one_is_not_won() {
        use Outcome::*;
        // Player 0 wins four, draws, then wins twice more.
        let games: Vec<Game> = [White, Black, White, Black, Draw, Black, White].iter().enumerate()
            .map(|(i, &o)| if i % 2 == 0 { g(0, 1, Some(o)) } else { g(1, 0, Some(o)) }).collect();
        let s = scores(2, &games);
        // 2 + 2 + 4 + 4 + 1 + 2 + 2, in halves.
        assert_eq!(s[0].points, 34);
        assert!(s[0].streak);
        assert_eq!(s[1].points, 2);
        assert!(!s[1].streak);
        assert!(!scores(2, &games[..5])[0].streak, "a draw ends the streak");
    }

    #[test]
    fn a_forfeit_win_is_two_and_leaves_the_streak_alone() {
        use Outcome::*;
        let games = [g(0, 1, Some(White)), g(0, 2, Some(White)), g(0, 1, Some(WhiteForfeit)), g(0, 2, Some(White))];
        let s = scores(3, &games);
        // 2 + 2 + 2 (forfeit) + 4 (still on the streak).
        assert_eq!(s[0].points, 20);
        // A forfeit loss ends a streak; a double forfeit is nothing to either.
        let games = [g(0, 1, Some(White)), g(0, 2, Some(White)), g(0, 1, Some(BlackForfeit)), g(0, 2, Some(White)), g(1, 2, Some(DoubleForfeit))];
        let s = scores(3, &games);
        assert_eq!(s[0].points, 4 + 4 + 0 + 4);
        assert!(!s[0].streak);
        assert_eq!((s[1].points, s[2].points), (4, 0));
    }
}
