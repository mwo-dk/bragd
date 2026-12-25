//! An arena's score: 2 for a win, 1 for a draw and 0 for a loss, with streaks. After two wins in
//! a row a player is on a streak, and each further win counts double, 4, until a Game is not
//! won. A forfeit win is worth 2, never doubled, and neither starts nor ends a streak; a forfeit
//! loss ends it. Points are in halves, as a Tournament's are.
//!
//! A player who went berserk (half their clock, no increment) scores one point more for a win
//! played on the board, as on Lichess: added after a streak doubles the win and never doubled
//! itself, so 3, or 5 on a streak. A berserk draw or loss scores as any other, and a forfeit win
//! gets no extra point.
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
    let mut out = vec![Score::default(); players];
    // Wins in a row, by player.
    let mut run = vec![0u32; players];
    for g in games {
        let Some(o) = g.result else { continue };
        for p in [g.white, g.black] {
            out[p].games += 1;
        }
        let (winner, loser) = match o {
            Outcome::White | Outcome::WhiteForfeit => (Some(g.white), Some(g.black)),
            Outcome::Black | Outcome::BlackForfeit => (Some(g.black), Some(g.white)),
            Outcome::Draw => {
                for p in [g.white, g.black] {
                    out[p].points += 2;
                    run[p] = 0;
                }
                (None, None)
            }
            Outcome::DoubleForfeit => {
                run[g.white] = 0;
                run[g.black] = 0;
                (None, None)
            }
        };
        if let (Some(w), Some(l)) = (winner, loser) {
            run[l] = 0;
            if o.played() {
                let berserk = g.berserk[usize::from(w == g.black)];
                out[w].points += if run[w] >= 2 { 8 } else { 4 } + if berserk { 2 } else { 0 };
                run[w] += 1;
            } else {
                out[w].points += 4;
            }
        }
    }
    for (s, r) in out.iter_mut().zip(run) {
        s.streak = r >= 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(white: usize, black: usize, result: Option<Outcome>) -> Game {
        Game { white, black, result, handicap: 0, playoff: None, berserk: [false; 2] }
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
        let games: Vec<Game> =
            [White, Black, White, Black, Draw, Black, White].iter().enumerate().map(|(i, &o)| if i % 2 == 0 { g(0, 1, Some(o)) } else { g(1, 0, Some(o)) }).collect();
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
        // 2 + 2, nothing for the forfeit loss, then 2: the streak was over.
        assert_eq!(s[0].points, 12);
        assert!(!s[0].streak);
        assert_eq!((s[1].points, s[2].points), (4, 0));
    }

    #[test]
    fn a_berserk_win_scores_one_more_never_doubled_and_a_berserk_loss_nothing_more() {
        use Outcome::*;
        let b = |white, black, o, berserk| Game { berserk, ..g(white, black, Some(o)) };
        // Player 0 berserk throughout: wins two, wins on the streak, draws, loses, wins.
        let games = [b(0, 1, White, [true, false]), b(1, 0, Black, [false, true]), b(0, 1, White, [true, true]), b(1, 0, Draw, [false, true]), b(0, 1, Black, [true, false]), b(0, 1, White, [true, false])];
        let s = scores(2, &games);
        // 3 + 3 + 5 (4 on the streak, + 1) + 1 + 0 + 3, in halves.
        assert_eq!(s[0].points, 30);
        // Player 1 went berserk in the third Game and lost it, and drew the fourth: 1, then 2 for the win.
        assert_eq!(s[1].points, 2 + 4);
        // A forfeit win is no Game played: berserk adds nothing to it.
        assert_eq!(scores(2, &[b(0, 1, WhiteForfeit, [true, false])])[0].points, 4);
        // The loser's berserk is not the winner's.
        assert_eq!(scores(2, &[b(0, 1, White, [false, true])])[0].points, 4);
    }

    #[test]
    fn an_arenas_standings_count_every_result_with_its_streaks() {
        use crate::tournament::{Player, Round, System, Tournament};
        use Outcome::*;
        let mut t = Tournament::new("Julearena", System::Arena, 9, "2026-12-22").unwrap();
        assert_eq!((t.rounds, t.tiebreaks.len()), (0, 0), "no Rounds and no tiebreaks");
        for name in ["Anna", "Bo", "Carl"] {
            t.register(Player { name: name.into(), ..Player::default() }).unwrap();
        }
        assert_eq!(t.can_pair(), Err(crate::club::Error::Invalid("tournaments.error.arena")));
        // Bo wins three in a row, the third doubled; a Game still on comes before the last.
        for (w, b, o) in [(1, 0, Some(White)), (2, 1, Some(Black)), (0, 2, None), (1, 0, Some(White))] {
            t.played.push(Round { games: vec![g(w, b, o)], ..Round::default() });
        }
        assert_eq!(t.points(), [0, 16, 0]);
        let s = t.standings();
        assert_eq!(s.iter().map(|s| (s.player, s.rank, s.points)).collect::<Vec<_>>(), [(1, 1, 16), (0, 2, 0), (2, 2, 0)]);
    }
}
