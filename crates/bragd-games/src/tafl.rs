//! The four tafl Variants, through `rules-tafl`.
//!
//! A move is its two squares run together, `f6f9`. A position is a picture of
//! the board, top rank first, rows joined by `/`: `X` attacker, `O` defender,
//! `K` king, `.` empty. The attackers move first from it.
//!
//! An initial position may follow its picture with OpenTafl's spelling of the
//! rules where they differ from the Variant's, as a game record from elsewhere
//! has them: `esc:e` (edge escape), `ks:w` (a king taken like a soldier) or
//! `ks:m` (three and an edge), `ka:n` (an unarmed king), `sw:n`/`w`/`s` (the
//! shieldwall), `efe:y` (the exit fort), `surf:n` (no encirclement), and
//! `cenp`, `cenhe` and `cenh` (the soldiers, `t` and `T`, that may pass the
//! empty throne, that it is hostile to empty, and always), and `atkf:n` for the
//! defenders moving first. The Variant gives the board and everything else.

use crate::{
    Awaiting, Board, GameError, Highlight, HighlightKind, LegalMove, Outcome, Placed, Seat, State,
    Variant,
};
use rules_tafl::{Game, Outcome as TaflOutcome, Position, Role, Ruleset, Side, Square};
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
            let (rules, first) = set_up(rules(variant), text)?;
            let picture = text.split_whitespace().next().unwrap_or_default();
            Game::from_position(rules, parse_picture(picture, rules.size, first)?)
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
                    match position.piece_at(square) {
                        Some(piece) if piece.side == Side::Attackers => 'X',
                        Some(piece) if piece.role == Role::King => 'K',
                        Some(_) => 'O',
                        None => '.',
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `rules` as the words after an initial position's picture change them, and the side that
/// moves first.
fn set_up(mut rules: Ruleset, text: &str) -> Result<(Ruleset, Side), GameError> {
    use rules_tafl::ruleset::{Escape, KingCapture, Shieldwall};
    let mut first = Side::Attackers;
    for word in text.split_whitespace().skip(1) {
        let bad = || GameError::bad_position(format!("{word:?} is not a tafl rule"));
        let yes = |v: &str| match v {
            "y" => Ok(true),
            "n" => Ok(false),
            _ => Err(bad()),
        };
        let (k, v) = word.split_once(':').ok_or_else(bad)?;
        match k {
            "esc" => rules.escape = match v {
                "c" => Escape::Corners,
                "e" => Escape::Edges,
                _ => return Err(bad()),
            },
            "ks" => rules.king_capture = match v {
                "s" => KingCapture::Surrounded,
                "m" => KingCapture::SurroundedOrAgainstAnEdge,
                "w" => KingCapture::LikeASoldier,
                _ => return Err(bad()),
            },
            "ka" => rules.armed_king = yes(v)?,
            "sw" => rules.shieldwall = match v {
                "n" => Shieldwall::None,
                "w" => Shieldwall::Weak,
                "s" => Shieldwall::WithCorners,
                _ => return Err(bad()),
            },
            "efe" => rules.exit_fort = yes(v)?,
            "surf" => rules.encirclement = yes(v)?,
            "atkf" => first = if yes(v)? { Side::Attackers } else { Side::Defenders },
            // The throne: soldiers that may pass it, empty (`cenp`); that it is hostile to, empty
            // (`cenhe`) and always (`cenh`). `t` is the attackers', `T` the defenders'.
            "cenp" => rules.soldiers_pass_the_empty_throne = v.contains('t'),
            "cenhe" => rules.empty_throne_is_hostile_to = [v.contains('t'), v.contains('T')],
            "cenh" => rules.occupied_throne_is_hostile_to_attackers = v.contains('t'),
            _ => return Err(bad()),
        }
    }
    Ok((rules, first))
}

/// The words [`set_up`] reads: where `rules` differs from the ruleset of its key, and
/// `atkf:n` when the defenders move first.
fn rule_words(rules: &Ruleset, first: Side) -> Vec<String> {
    use rules_tafl::ruleset::{Escape, KingCapture, Shieldwall};
    let base = Ruleset::from_key(rules.key).unwrap_or(*rules);
    let yes = |b: bool| if b { "y" } else { "n" };
    let mut words = Vec::new();
    if rules.escape != base.escape {
        words.push(format!("esc:{}", if rules.escape == Escape::Edges { "e" } else { "c" }));
    }
    if rules.king_capture != base.king_capture {
        words.push(format!("ks:{}", match rules.king_capture {
            KingCapture::Surrounded => "s",
            KingCapture::SurroundedOrAgainstAnEdge => "m",
            KingCapture::LikeASoldier => "w",
        }));
    }
    if rules.armed_king != base.armed_king {
        words.push(format!("ka:{}", yes(rules.armed_king)));
    }
    if rules.shieldwall != base.shieldwall {
        words.push(format!("sw:{}", match rules.shieldwall {
            Shieldwall::None => "n",
            Shieldwall::Weak => "w",
            Shieldwall::WithCorners => "s",
        }));
    }
    if rules.exit_fort != base.exit_fort {
        words.push(format!("efe:{}", yes(rules.exit_fort)));
    }
    if rules.encirclement != base.encirclement {
        words.push(format!("surf:{}", yes(rules.encirclement)));
    }
    let soldiers = |a: bool, d: bool| format!("{}{}", if a { "t" } else { "" }, if d { "T" } else { "" });
    if rules.soldiers_pass_the_empty_throne != base.soldiers_pass_the_empty_throne {
        let pass = rules.soldiers_pass_the_empty_throne;
        words.push(format!("cenp:{}", soldiers(pass, pass)));
    }
    if rules.empty_throne_is_hostile_to != base.empty_throne_is_hostile_to {
        let [a, d] = rules.empty_throne_is_hostile_to;
        words.push(format!("cenhe:{}", soldiers(a, d)));
    }
    if rules.occupied_throne_is_hostile_to_attackers != base.occupied_throne_is_hostile_to_attackers {
        words.push(format!("cenh:{}", soldiers(rules.occupied_throne_is_hostile_to_attackers, false)));
    }
    if first == Side::Defenders {
        words.push("atkf:n".into());
    }
    words
}

/// The initial position of a game under `rules` from `position`: its picture, then the rules'
/// words.
pub(crate) fn setup(position: &Position, rules: &Ruleset) -> String {
    std::iter::once(picture(position)).chain(rule_words(rules, position.to_move())).collect::<Vec<_>>().join(" ")
}

/// Checks a stored picture before the crate reads it, because the crate panics on a bad one.
fn parse_picture(text: &str, size: u8, first: Side) -> Result<Position, GameError> {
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
                'X' | 'O' | '.' => {}
                'K' => kings += 1,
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
                let sprite = match (piece.side, piece.role) {
                    (Side::Attackers, _) => "tafl-aS",
                    (Side::Defenders, Role::King) => "tafl-dK",
                    (Side::Defenders, _) => "tafl-dS",
                };
                pieces.push(Placed {
                    x: file,
                    y: rank,
                    square: square.to_string(),
                    sprite: sprite.to_string(),
                    count: 1,
                });
            }
        }
    }

    let mut highlights: Vec<Highlight> = std::iter::once(position.throne())
        .chain(position.corners())
        .map(|square| highlight(square, HighlightKind::Marked))
        .collect();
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
            files: info.files,
            ranks: info.ranks,
            chequered: info.chequered,
            pieces,
            highlights,
            ..Board::default()
        },
    }
}

fn outcome_of(variant: Variant, outcome: TaflOutcome) -> Outcome {
    let reason = match outcome {
        TaflOutcome::Attackers(win) => format!("{win:?}"),
        TaflOutcome::Defenders(win) => format!("{win:?}"),
        TaflOutcome::Draw(reason) => format!("{reason:?}"),
    };
    let winner = outcome.winner();
    Outcome {
        winner: winner.map(|side| seat(variant, side)),
        reason: crate::chess::camel(&reason),
        result: match winner {
            Some(Side::Attackers) => "1-0",
            Some(Side::Defenders) => "0-1",
            None => "1/2-1/2",
        }
        .to_string(),
    }
}
