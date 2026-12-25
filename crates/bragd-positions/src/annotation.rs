//! Annotations: a move's mark (?? ? ?! ! !!), the better move and its line, and named motifs.
//! Bragd words them in the reader's language from its own texts; the store keeps them as
//! structured rows, keyed like Evaluations and by the move (`Store::put_annotation`).
//!
//! A mark comes from two Evaluations, of the position before the move and after it, read from
//! the mover's side, in the units of their score kind:
//!
//! | Kind | Units | `?!` | `?` | `??` | Already won |
//! |---|---|---|---|---|---|
//! | cp, mate | centipawns, capped at 1000 either way; a mate counts as 1000 | 50 | 100 | 300 | 300 |
//! | winrate (go) | percentage points of the chance to win | 5 | 10 | 20 | 90 |
//! | equity (backgammon) | points per game | 0.04 | 0.08 | 0.16 | 1.0 |
//!
//! A move that lost at least the `?!`, `?` or `??` amount gets that mark. The Engine's own best
//! move, played, where its second choice is worse by at least the `?` amount gets `!`, and by
//! at least the `??` amount `!!`, unless the mover was already winning by the last column.

use serde::{Deserialize, Serialize};

pub use bragd_analysis::annotation::{CAP, Mark, Motif, UR_WIN_RATE, gap, mark, mark_by, missed_mate, thresholds};

use crate::Edition;

/// One move's Annotation, by one Edition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub family: String,
    pub variant: String,
    /// The key of the position the move was played in.
    pub key: u64,
    /// The move, in the Engine's notation.
    pub mv: String,
    pub edition: Edition,
    pub mark: Option<Mark>,
    /// The Engine's line from the position before, when its first move is not the one played;
    /// empty otherwise. Moves in the Engine's notation, separated by spaces.
    pub better: String,
    pub motifs: Vec<Motif>,
    /// The lesser depth of the two Evaluations it comes from.
    pub depth: u32,
    /// The later time of the two, in seconds since 1970.
    pub time: i64,
}
