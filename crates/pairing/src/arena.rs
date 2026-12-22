//! Arena pairing: no Rounds. Whoever is free waits in a queue, and every few seconds the
//! queue is paired at once: by score, then by rating, the two nearest each other playing,
//! and never the same two twice in a row.

/// A player waiting for their next Game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The caller's own id for the player.
    pub id: usize,
    /// The arena score, in the caller's unit.
    pub score: u32,
    pub rating: u32,
    /// The id of the opponent of their last Game, if they played one.
    pub last: Option<usize>,
    /// Games had with White less Games had with Black.
    pub whites: i32,
}

/// The queue's pairs, White's id first. The queue is ordered by score, then rating, highest
/// first (then by id); each player in turn, from the top, meets the first one below them they
/// may meet. Two may not meet when either's last opponent was the other, or when `apart` says
/// so (a block). Whoever is left over waits for the next tick. White goes to the one of the two
/// with fewer Whites, and to the higher placed of the two when they are level.
pub fn pair(queue: &[Waiting], apart: impl Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
    let mut order: Vec<&Waiting> = queue.iter().collect();
    order.sort_by(|a, b| b.score.cmp(&a.score).then(b.rating.cmp(&a.rating)).then(a.id.cmp(&b.id)));
    let mut taken = vec![false; order.len()];
    let mut out = vec![];
    for i in 0..order.len() {
        if taken[i] {
            continue;
        }
        let a = order[i];
        let may = |b: &Waiting| a.last != Some(b.id) && b.last != Some(a.id) && !apart(a.id, b.id);
        let Some(j) = (i + 1..order.len()).find(|&j| !taken[j] && may(order[j])) else {
            continue;
        };
        taken[i] = true;
        taken[j] = true;
        let b = order[j];
        out.push(if b.whites < a.whites { (b.id, a.id) } else { (a.id, b.id) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(id: usize, score: u32, rating: u32) -> Waiting {
        Waiting { id, score, rating, last: None, whites: 0 }
    }

    #[test]
    fn the_queue_is_paired_by_score_then_rating() {
        let q = [w(1, 0, 1500), w(2, 4, 1400), w(3, 0, 1900), w(4, 4, 1300)];
        assert_eq!(pair(&q, |_, _| false), vec![(2, 4), (3, 1)]);
    }

    #[test]
    fn the_same_two_never_meet_twice_in_a_row() {
        let mut q = [w(1, 4, 1800), w(2, 4, 1700), w(3, 2, 1600)];
        q[0].last = Some(2);
        q[1].last = Some(1);
        // 1 skips 2 and meets 3; 2 waits.
        assert_eq!(pair(&q, |_, _| false), vec![(1, 3)]);
        // Only the two of them: nobody is paired.
        assert_eq!(pair(&q[..2], |_, _| false), vec![]);
        // Either one's last opponent is enough.
        let mut q = [w(1, 4, 1800), w(2, 4, 1700)];
        q[1].last = Some(1);
        assert_eq!(pair(&q, |_, _| false), vec![]);
    }

    #[test]
    fn blocked_players_are_never_paired() {
        let q = [w(1, 0, 1800), w(2, 0, 1700), w(3, 0, 1600), w(4, 0, 1500)];
        let blocked = |a: usize, b: usize| (a, b) == (1, 2) || (a, b) == (2, 1);
        assert_eq!(pair(&q, blocked), vec![(1, 3), (2, 4)]);
    }

    #[test]
    fn the_odd_one_out_waits() {
        let q = [w(1, 0, 1800), w(2, 0, 1700), w(3, 0, 1600)];
        assert_eq!(pair(&q, |_, _| false), vec![(1, 2)]);
        assert_eq!(pair(&q[..1], |_, _| false), vec![]);
        assert_eq!(pair(&[], |_, _| false), vec![]);
    }

    #[test]
    fn white_goes_to_who_had_it_less() {
        let mut q = [w(1, 0, 1800), w(2, 0, 1700)];
        q[0].whites = 1;
        assert_eq!(pair(&q, |_, _| false), vec![(2, 1)]);
        q[1].whites = 2;
        assert_eq!(pair(&q, |_, _| false), vec![(1, 2)]);
    }

    #[test]
    fn level_players_are_ordered_by_id() {
        let q = [w(9, 0, 1500), w(3, 0, 1500)];
        assert_eq!(pair(&q, |_, _| false), vec![(3, 9)]);
    }
}
