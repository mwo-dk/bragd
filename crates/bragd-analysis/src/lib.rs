//! Analysis and review of board games without a board: the protocols engines speak, as state
//! machines over lines, the options an engine offers, its scores, and the judging of a move
//! from the evaluations before and after it.
//!
//! | Part | Module | How it is used |
//! |---|---|---|
//! | Talking to an engine | [`protocol`] | `Protocol::dialect()`; write `hello()`, hand each line to `greeted` until `Step::Ready`; then `position`, `go`, and each line to `read`, which gives `Event`s |
//! | Its options | [`options`] | `parse_option` and `parse_ucci_option` read them (the dialect does, into `About`); `engine_key` names an engine apart from its version |
//! | Judging a move | [`annotation`] | `mark(before, after, mover_first, gap)` gives a `Mark`; `gap` from the engine's best and second lines; `missed_mate` |
//!
//! Plain types and functions only: no trait objects, callbacks or threads. Nothing here starts
//! a process, reads a clock, opens a file or goes on the network; the host runs the engine and
//! passes its lines in. Serde's derives are behind the `serde` feature.

pub mod annotation;
pub mod options;
pub mod protocol;
