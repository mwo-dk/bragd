//! The four tafl Variants, through `rules-tafl`.
//!
//! A move is its two squares run together, `f6f9`. A position is a picture of
//! the board, top rank first, rows joined by `/`: `X` attacker, `O` defender,
//! `K` king, `.` empty, and OpenTafl's letters for the other pieces, lower case
//! for the attackers: `n` knight, `c` commander, `m` mercenary, `g` guard. Its
//! board is as wide as the picture, from 7 to 19 squares. The attackers move
//! first from it.
//!
//! An initial position may follow its picture with OpenTafl's spelling of the
//! rules where they differ from the Variant's, as a game record from elsewhere
//! has them: the rules entries `rules_tafl::Rules::set_otn` reads (`esc:e`,
//! `ks:c`, `ka:a`, `cenh:tTK`…), and `atkf:n` for the defenders moving first.
//! The Variant gives the board and everything else.

use crate::{
    Awaiting, Board, GameError, Highlight, HighlightKind, LegalMove, Outcome, Placed, Seat, State,
    Variant,
};
use rules_tafl::{AttackerWin, DefenderWin, DrawReason, Game, Outcome as TaflOutcome, Piece, Position, Role, Rules, Ruleset, Side, Square};
use std::collections::BTreeMap;

fn rules(variant: Variant) -> Ruleset {
    Ruleset::from_key(variant.key()).expect("every tafl Variant key is a rules-tafl key")
}

pub(crate) fn start(variant: Variant) -> String {
    picture(&rules(variant).starting_position())
}

pub(crate) fn replay(
    variant: Variant,
    initial: Option<&str>,
    entries: &[&str],
) -> Result<State, GameError> {
    let mut game = match initial {
        Some(text) => {
            let picture = text.split_whitespace().next().unwrap_or_default();
            // The board is the picture's; the rest of the rules the Variant's.
            let size = u8::try_from(picture.split('/').count()).unwrap_or(0);
            let base = Ruleset { size, ..rules(variant) };
            let (rules, first) = set_up(Rules::from(base), text)?;
            Game::from_rules(rules, parse_picture(picture, size, first)?)
        }
        None => Game::new(rules(variant)),
    };
    for (index, entry) in entries.iter().enumerate() {
        game.play_wire(entry)
            .map_err(|e| GameError::refused(index, entry, e))?;
    }
    Ok(state(variant, &game))
}

pub(crate) fn picture(position: &Position) -> String {
    let size = position.size();
    (0..size)
        .rev()
        .map(|rank| {
            (0..size)
                .map(|file| {
                    let square = Square::from_file_rank(file, rank).expect("on the board");
                    position.piece_at(square).map_or('.', |piece| piece.picture())
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `rules` as the words after an initial position's picture change them, and the side that
/// moves first.
fn set_up(mut rules: Rules, text: &str) -> Result<(Rules, Side), GameError> {
    let mut first = Side::Attackers;
    for word in text.split_whitespace().skip(1) {
        let bad = || GameError::bad_position(format!("{word:?} is not a tafl rule"));
        match word.split_once(':').ok_or_else(bad)? {
            ("atkf", "y") => first = Side::Attackers,
            ("atkf", "n") => first = Side::Defenders,
            (k, v) if rules.set_otn(k, v) => {}
            _ => return Err(bad()),
        }
    }
    Ok((rules, first))
}

/// The initial position of a game under `rules` from `position`: its picture, then the words
/// [`set_up`] reads, where `rules` differs from the ruleset of its key, and `atkf:n` when the
/// defenders move first.
pub(crate) fn setup(position: &Position, rules: &Rules) -> String {
    let base = Rules::from_key(rules.key).unwrap_or(*rules);
    let first = (position.to_move() == Side::Defenders).then(|| "atkf:n".to_string());
    std::iter::once(picture(position)).chain(rules.otn_words(&base)).chain(first).collect::<Vec<_>>().join(" ")
}

/// Checks a stored picture before the crate reads it, because the crate panics on a bad one.
fn parse_picture(text: &str, size: u8, first: Side) -> Result<Position, GameError> {
    if !rules_tafl::board::SIZES.contains(&size) {
        return Err(GameError::bad_position(format!("a tafl board is not {size} squares wide")));
    }
    let rows: Vec<&str> = text.split('/').collect();
    if rows.len() != size as usize {
        return Err(GameError::bad_position(format!(
            "this board has {size} rows, not {}",
            rows.len()
        )));
    }
    let mut kings = 0;
    for row in &rows {
        if row.chars().count() != size as usize {
            return Err(GameError::bad_position(format!(
                "{row:?} is not {size} squares wide"
            )));
        }
        for character in row.chars() {
            match character {
                '.' => {}
                'K' => kings += 1,
                other if Piece::from_picture(other).is_some() => {}
                other => {
                    return Err(GameError::bad_position(format!("{other:?} is not a piece")));
                }
            }
        }
    }
    if kings != 1 {
        return Err(GameError::bad_position(format!(
            "a board has one king, not {kings}"
        )));
    }
    Ok(Position::from_picture(&rows, first))
}

fn seat(variant: Variant, side: Side) -> Seat {
    Seat::of(variant, side.index() as u8)
}

fn highlight(square: Square, kind: HighlightKind) -> Highlight {
    Highlight {
        x: square.file(),
        y: square.rank(),
        kind,
    }
}

fn state(variant: Variant, game: &Game) -> State {
    let position = game.position();
    let size = position.size();
    let over = game.outcome().is_some();

    let moves = game
        .legal_moves()
        .into_iter()
        .map(|mv| LegalMove {
            wire: mv.to_wire(),
            notation: mv.to_wire(),
            from: Some(mv.from.to_string()),
            to: Some(mv.to.to_string()),
            drop: None,
        })
        .collect();

    let mut pieces = Vec::new();
    for rank in 0..size {
        for file in 0..size {
            let square = Square::from_file_rank(file, rank).expect("on the board");
            if let Some(piece) = position.piece_at(square) {
                let side = match piece.side {
                    Side::Attackers => 'a',
                    Side::Defenders => 'd',
                };
                let role = match piece.role {
                    Role::King => 'K',
                    Role::Knight => 'N',
                    Role::Commander => 'C',
                    Role::Mercenary => 'M',
                    Role::Guard => 'G',
                    _ => 'S',
                };
                let sprite = format!("tafl-{side}{role}");
                pieces.push(Placed {
                    x: file,
                    y: rank,
                    square: square.to_string(),
                    sprite,
                    count: 1,
                });
            }
        }
    }

    // The squares the rules give a meaning: the throne, the corners and any fortresses.
    let rules = game.full_rules();
    let marked = rules.centre | rules.corners | rules.attacker_fortresses.squares | rules.defender_fortresses.squares;
    let mut highlights: Vec<Highlight> = marked.map(|square| highlight(square, HighlightKind::Marked)).collect();
    if let Some(last) = game.moves().last() {
        highlights.push(highlight(last.from, HighlightKind::LastMove));
        highlights.push(highlight(last.to, HighlightKind::LastMove));
    }

    let info = variant.info();
    State {
        variant,
        position: picture(position),
        to_move: (!over).then(|| seat(variant, position.to_move())),
        awaiting: if over { Awaiting::Nothing } else { Awaiting::Move },
        moves,
        steps: Vec::new(),
        targets: BTreeMap::new(),
        throws: Vec::new(),
        history: game.moves().iter().map(|mv| mv.to_wire()).collect(),
        numbers: Vec::new(),
        written: Vec::new(),
        check: false,
        forced: None,
        passed: None,
        outcome: game.outcome().map(|outcome| outcome_of(variant, outcome)),
        board: Board {
            cells: (0..size).flat_map(|y| (0..size).map(move |x| (x, y))).map(|(x, y)| crate::Cell { x, y, square: Square::from_file_rank(x, y).expect("on the board").to_string() }).collect(),
            geometry: info.geometry,
            files: size,
            ranks: size,
            chequered: info.chequered,
            pieces,
            highlights,
            ..Board::default()
        },
    }
}

/// Every reason a tafl Game can end for, as `Outcome::reason` carries it. Each has
/// the text `outcome.tafl.<reason>` in every language. `repetition` is the threefold
/// rule, a win or a draw by the rules.
pub const REASONS: [&str; 9] = ["kingCaptured", "encirclement", "defendersStuck", "escape", "exitFort", "attackersStuck", "tooLong", "agreement", "repetition"];

fn reason(outcome: TaflOutcome) -> &'static str {
    match outcome {
        TaflOutcome::Attackers(AttackerWin::KingCaptured) => "kingCaptured",
        TaflOutcome::Attackers(AttackerWin::Encirclement) => "encirclement",
        TaflOutcome::Attackers(AttackerWin::DefendersStuck) => "defendersStuck",
        TaflOutcome::Defenders(DefenderWin::Escape) => "escape",
        TaflOutcome::Defenders(DefenderWin::ExitFort) => "exitFort",
        TaflOutcome::Defenders(DefenderWin::AttackersStuck) => "attackersStuck",
        TaflOutcome::Draw(DrawReason::TooLong) => "tooLong",
        TaflOutcome::Draw(DrawReason::Agreement) => "agreement",
        TaflOutcome::Attackers(AttackerWin::Repetition) => "repetition",
        TaflOutcome::Defenders(DefenderWin::Repetition) => "repetition",
        TaflOutcome::Draw(DrawReason::Repetition) => "repetition",
        // An ending a newer rules-tafl adds: the Game shows who won, with no reason line.
        _ => "",
    }
}

fn outcome_of(variant: Variant, outcome: TaflOutcome) -> Outcome {
    let winner = outcome.winner();
    Outcome {
        winner: winner.map(|side| seat(variant, side)),
        reason: reason(outcome).to_string(),
        result: match winner {
            Some(Side::Attackers) => "1-0",
            Some(Side::Defenders) => "0-1",
            None => "1/2-1/2",
        }
        .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_a_tafl_game_ends_has_a_listed_reason_of_its_own() {
        let all = [
            TaflOutcome::Attackers(AttackerWin::KingCaptured),
            TaflOutcome::Attackers(AttackerWin::Encirclement),
            TaflOutcome::Attackers(AttackerWin::DefendersStuck),
            TaflOutcome::Defenders(DefenderWin::Escape),
            TaflOutcome::Defenders(DefenderWin::ExitFort),
            TaflOutcome::Defenders(DefenderWin::AttackersStuck),
            TaflOutcome::Draw(DrawReason::TooLong),
            TaflOutcome::Draw(DrawReason::Agreement),
            TaflOutcome::Attackers(AttackerWin::Repetition),
            TaflOutcome::Defenders(DefenderWin::Repetition),
            TaflOutcome::Draw(DrawReason::Repetition),
        ];
        let reasons = all.map(reason);
        assert!(reasons.iter().all(|r| REASONS.contains(r)), "{reasons:?}");
        // Only the threefold rule shares its reason, whoever it gives the Game to.
        assert_eq!(reasons.iter().copied().collect::<std::collections::BTreeSet<_>>(), REASONS.into_iter().collect(), "a listed reason no ending has");
    }
}
