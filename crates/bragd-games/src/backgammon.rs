//! Backgammon, through `rules-backgammon`.
//!
//! The record is the crate's own entries: a roll (`5-3`), then the turn played
//! with it (`13/8 8/5`, `(no play)`), and the cube words `double`, `take` and
//! `drop`. A roll is written by whoever threw it; nothing here throws.
//!
//! The initial position names who the opening roll seated first, `white` or
//! `black`, and `crawford` after it for a match's Crawford game, played with the cube out of
//! play (`white crawford`, or `crawford` alone before the opening roll); with
//! none, White moves first. The board has no standard text form,
//! so [`State::position`] is a picture of Bragd's own:
//! `B1,-,…,W2 bar:0/0 off:0/0 cube:1- w`, points in White's numbering 1 to 24.
//! The initial position may be such a picture too, for a game set up part way
//! through or from another array (nackgammon, hypergammon). Either may end in
//! `beavers`, for a money game that allows them.
//!
//! On the drawn board `x` is the point number in White's numbering (1 to 24),
//! White's bar is `x = 0` and Black's bar is `x = 25`, and `y` is always 0.

use crate::{
    Awaiting, Board, CubeView, GameError, Hand, HandPiece, Highlight, HighlightKind, Label,
    LegalMove, Outcome, Placed, Seat, State, Variant,
};
use rules_backgammon::board::{index_of, number_at};
use rules_backgammon::position::Layout;
use rules_backgammon::{
    Concession, Continuation, Cube, Destination, Entry, Game, Needed, Origin, POINTS, Play,
    Position, Side, Turn, WinReason,
};
use std::collections::BTreeMap;

pub(crate) fn start() -> String {
    "white".to_string()
}

fn first_mover(text: &str) -> Result<Side, GameError> {
    match text.trim().to_ascii_lowercase().as_str() {
        "white" | "w" => Ok(Side::White),
        "black" | "b" => Ok(Side::Black),
        other => Err(GameError::bad_position(format!(
            "{other:?} is not who moves first; say white or black"
        ))),
    }
}

/// The game an initial position starts: who moves first (White when it is left out), or a
/// [`picture`]; then `crawford` for the Crawford game, whose cube is out of play, or `beavers`.
fn set_up(text: &str) -> Result<Game, GameError> {
    let mut text = text.trim();
    let (mut beavers, mut crawford) = (false, false);
    loop {
        if let Some(rest) = text.strip_suffix("beavers") {
            (text, beavers) = (rest.trim_end(), true);
        } else if let Some(rest) = text.strip_suffix("crawford") {
            (text, crawford) = (rest.trim_end(), true);
        } else {
            break;
        }
    }
    let (position, cube) = if text.contains(',') {
        from_picture(text).ok_or_else(|| GameError::bad_position(format!("{text:?} is not a backgammon position")))?
    } else {
        let first = if text.is_empty() { Side::White } else { first_mover(text)? };
        (Position::starting_with(first), Cube::centred())
    };
    let cube = if crawford { Cube::out_of_play() } else { cube };
    Ok(Game::with_cube(position, cube).with_beavers(beavers))
}

/// A [`picture`] read back: the position and the cube.
fn from_picture(text: &str) -> Option<(Position, Cube)> {
    let [points, bar, off, cube, to_move] = text.split_whitespace().collect::<Vec<_>>()[..] else {
        return None;
    };
    let points: Vec<&str> = points.split(',').collect();
    if points.len() != POINTS {
        return None;
    }
    let pair = |field: &str, name: &str| -> Option<[u8; 2]> {
        let (w, b) = field.strip_prefix(name)?.split_once('/')?;
        Some([w.parse().ok()?, b.parse().ok()?])
    };
    let (bar, off) = (pair(bar, "bar:")?, pair(off, "off:")?);
    let mut layouts: [Vec<(u8, u8)>; 2] = [vec![], vec![]];
    for (index, point) in points.iter().enumerate() {
        if *point == "-" {
            continue;
        }
        let side = match point.as_bytes().first()? {
            b'W' => Side::White,
            b'B' => Side::Black,
            _ => return None,
        };
        layouts[side.index()].push((number_at(side, index), point[1..].parse().ok()?));
    }
    let layout = |side: Side| Layout { points: &layouts[side.index()], bar: bar[side.index()], off: off[side.index()] };
    let checkers = layouts[0].iter().map(|p| p.1).try_fold(bar[0].checked_add(off[0])?, u8::checked_add)?;
    let to_move = match to_move {
        "w" => Side::White,
        "b" => Side::Black,
        _ => return None,
    };
    let position = Position::from_parts_of(layout(Side::White), layout(Side::Black), to_move, checkers)?;
    let cube = cube.strip_prefix("cube:")?;
    let owner = match cube.as_bytes().last()? {
        b'w' => Some(Side::White),
        b'b' => Some(Side::Black),
        b'-' => None,
        _ => return None,
    };
    Some((position, Cube::new(cube[..cube.len() - 1].parse().ok()?, owner)?))
}

/// The initial position of a game from `position` with `cube`, a [`picture`]; `beavers` when
/// they are allowed.
pub(crate) fn setup_picture(position: &Position, cube: Cube, beavers: bool) -> String {
    let picture = picture(&Game::with_cube(*position, cube));
    if beavers { format!("{picture} beavers") } else { picture }
}

pub(crate) fn replay(initial: Option<&str>, entries: &[&str]) -> Result<State, GameError> {
    let (game, resigned) = game(initial, entries)?;
    let mut state = state(&game, &[]);
    // A resignation is not one of the crate's entries, so the record carries it here.
    state.history.extend(resigned);
    Ok(state)
}

fn game(initial: Option<&str>, entries: &[&str]) -> Result<(Game, Option<String>), GameError> {
    let mut game = match initial {
        Some(text) => set_up(text)?,
        None => Game::new(),
    };
    let mut resigned = None;
    for (index, entry) in entries.iter().enumerate() {
        if let Some(grade) = concession(entry) {
            let side = game
                .needs()
                .ok_or_else(|| GameError::refused(index, entry, "the Game is over"))?
                .side();
            game.resign(side, grade)
                .map_err(|e| GameError::refused(index, entry, e))?;
            resigned = Some(entry.to_string());
            continue;
        }
        game.play_wire(entry)
            .map_err(|e| GameError::refused(index, entry, e))?;
    }
    Ok((game, resigned))
}

/// A turn played one checker at a time: what `part`, the checkers moved so far in the mover's
/// numbering (`13/8`), comes to.
pub(crate) enum Step {
    /// The dice are used: the whole turn, to play as an entry.
    Turn(String),
    /// More to play: the board with `part` moved, and the moves that may come next.
    Part(Box<State>),
}

pub(crate) fn step(initial: Option<&str>, entries: &[&str], part: &[&str]) -> Result<Step, GameError> {
    let (game, _) = game(initial, entries)?;
    let text = part.join(" ");
    let refused = || GameError::refused(entries.len(), &text, "that checker cannot go there");
    let plays = Turn::parse(&text).ok_or_else(refused)?.plays().to_vec();
    match game.continue_turn(&plays).ok_or_else(refused)? {
        Continuation::Complete(turn) => Ok(Step::Turn(turn.to_string())),
        Continuation::More(_) => Ok(Step::Part(Box::new(state(&game, &plays)))),
    }
}

/// The opening throw from White's die and Black's: who moves first (`white` or
/// `black`, the initial position) and the roll, or `None` on a tie.
pub(crate) fn opening(white: u8, black: u8) -> Option<(String, String)> {
    let (side, roll) = rules_backgammon::dice::opening(white, black)?;
    let first = match side {
        Side::White => "white",
        Side::Black => "black",
    };
    Some((first.to_string(), roll.to_string()))
}

/// The three resignations, as entries: the side to act concedes at the grade it names.
const RESIGNATIONS: [(&str, Concession); 3] = [
    ("resign", Concession::Single),
    ("resign_gammon", Concession::Gammon),
    ("resign_backgammon", Concession::Backgammon),
];

fn concession(entry: &str) -> Option<Concession> {
    RESIGNATIONS.iter().find(|(word, _)| *word == entry.trim()).map(|&(_, grade)| grade)
}

fn seat(side: Side) -> Seat {
    Seat::of(Variant::Backgammon, side.index() as u8)
}

pub(crate) fn sprite(side: Side) -> &'static str {
    match side {
        Side::White => "backgammon-w",
        Side::Black => "backgammon-b",
    }
}

/// A place in White's numbering: a point number, `bar` or `off`.
fn origin(mover: Side, from: Origin) -> String {
    match from {
        Origin::Bar => "bar".to_string(),
        Origin::Point(n) => (index_of(mover, n) + 1).to_string(),
    }
}

fn destination(mover: Side, to: Destination) -> String {
    match to {
        Destination::Off => "off".to_string(),
        Destination::Point(n) => (index_of(mover, n) + 1).to_string(),
    }
}

fn bar_x(side: Side) -> u8 {
    match side {
        Side::White => 0,
        Side::Black => 25,
    }
}

fn turn_move(mover: Side, turn: &Turn) -> LegalMove {
    let first = turn.plays().first();
    LegalMove {
        wire: turn.to_string(),
        notation: turn.to_string(),
        from: first.map(|play| origin(mover, play.from)),
        to: first.map(|play| destination(mover, play.to)),
        drop: None,
    }
}

/// Every roll two dice can make, high die first: `6-6`, `6-5`, … `1-1`.
fn all_rolls() -> Vec<String> {
    (1..=6u8)
        .rev()
        .flat_map(|high| (1..=high).rev().map(move |low| format!("{high}-{low}")))
        .collect()
}

/// The Game's state, with the checkers of `part` already moved on the board.
fn state(game: &Game, part: &[Play]) -> State {
    let position = &part.iter().fold(*game.position(), |p, &play| p.after_play(play));
    let cube = game.cube();
    let needs = game.needs();
    // One search of the legal sequences answers the turns, the next checker and the dice left.
    let so_far = game.so_far(part);
    let turns = so_far.as_ref().map(|s| s.turns.as_slice()).unwrap_or_default();

    let (awaiting, mut moves, throws) = match needs {
        None => (Awaiting::Nothing, Vec::new(), Vec::new()),
        Some(Needed::Roll { side }) => {
            let mut moves = Vec::new();
            // A double of the mover's own, or a beaver straight after a take.
            if (cube.may_double(side) && !game.is_opening()) || game.may_beaver().is_some() {
                moves.push(LegalMove::plain("double".to_string()));
            }
            // The opening roll is one die each, thrown again on a tie: never a double.
            let opening = game.is_opening();
            let throws = all_rolls()
                .into_iter()
                .filter(|roll| !opening || roll.split_once('-').is_some_and(|(a, b)| a != b))
                .collect();
            (Awaiting::Throw, moves, throws)
        }
        Some(Needed::Turn { side, .. }) => (
            Awaiting::Move,
            turns.iter().map(|turn| turn_move(side, turn))
                .collect(),
            Vec::new(),
        ),
        // A beaver or a raccoon is taken, never dropped.
        Some(Needed::Answer { .. }) => (
            Awaiting::Move,
            ["take", "drop"][..if cube.is_beaver() { 1 } else { 2 }].iter().map(|w| LegalMove::plain(w.to_string())).collect(),
            Vec::new(),
        ),
    };

    // The next checker to move, by every legal way to finish the turn.
    let steps = match (needs, so_far.as_ref().and_then(|s| s.next.as_ref())) {
        (Some(Needed::Turn { side, .. }), Some(Continuation::More(next))) => next
            .iter()
            .map(|&play| LegalMove {
                wire: play.to_string(),
                notation: play.to_string(),
                from: Some(origin(side, play.from)),
                to: Some(destination(side, play.to)),
                drop: None,
            })
            .collect(),
        _ => Vec::new(),
    };

    // Offered on a roll or a turn; a Side answering a double concedes by dropping.
    if matches!(needs, Some(Needed::Roll { .. } | Needed::Turn { .. })) {
        moves.extend(RESIGNATIONS.iter().map(|(word, _)| LegalMove::plain(word.to_string())));
    }

    let mut pieces = Vec::new();
    for index in 0..POINTS {
        let point = position.point_at(index);
        if let Some(owner) = point.owner() {
            let number = number_at(Side::White, index);
            pieces.push(Placed {
                x: number,
                y: 0,
                square: number.to_string(),
                sprite: sprite(owner).to_string(),
                count: point.count(),
            });
        }
    }
    for side in Side::ALL {
        if position.bar(side) > 0 {
            pieces.push(Placed {
                x: bar_x(side),
                y: 0,
                square: "bar".to_string(),
                sprite: sprite(side).to_string(),
                count: position.bar(side),
            });
        }
    }

    let mut highlights = Vec::new();
    if let Some((mover, turn)) = game.last_turn() {
        for play in turn.plays() {
            let from = match play.from {
                Origin::Bar => Some(bar_x(mover)),
                Origin::Point(n) => Some(index_of(mover, n) as u8 + 1),
            };
            let to = match play.to {
                Destination::Point(n) => Some(index_of(mover, n) as u8 + 1),
                Destination::Off => None,
            };
            for x in [from, to].into_iter().flatten() {
                highlights.push(Highlight {
                    x,
                    y: 0,
                    kind: HighlightKind::LastMove,
                });
            }
        }
    }

    let off = Side::ALL
        .into_iter()
        .map(|side| Hand {
            seat: seat(side).index,
            pieces: vec![HandPiece {
                sprite: sprite(side).to_string(),
                count: position.off(side),
            }],
        })
        .collect();

    let dice = game.pending_roll().map(|roll| roll.dice()).unwrap_or_default();
    // A die is unused while one of its value is left. Matched from the right, so a double
    // greys its dice from the left.
    let mut left = so_far.as_ref().and_then(|s| s.dice_left.clone()).unwrap_or_default();
    let mut used: Vec<bool> = dice
        .iter()
        .rev()
        .map(|die| match left.iter().position(|d| d == die) {
            Some(i) => {
                left.remove(i);
                false
            }
            None => true,
        })
        .collect();
    used.reverse();
    // Each point printed in the numbering of the Side to act, as its moves are written; White's
    // once the Game is over.
    let reader = needs.map_or(Side::White, |needed| needed.side());
    let labels = (0..POINTS)
        .map(|index| Label { x: number_at(Side::White, index), y: 0, text: number_at(reader, index).to_string() })
        .collect();
    // The opening throw is one die each, the higher one the starter's: whose each die is, while
    // the starter plays it.
    let starter = game.initial_position().to_move();
    let opening = match (game.entries(), dice.as_slice()) {
        ([Entry::Roll(_)], [_, _]) if game.initial_position().is_an_opening_array() => {
            vec![seat(starter).index, seat(starter.other()).index]
        }
        _ => Vec::new(),
    };
    let info = Variant::Backgammon.info();
    State {
        variant: Variant::Backgammon,
        position: picture(game),
        to_move: needs.map(|needed| seat(needed.side())),
        awaiting,
        moves,
        steps: steps.clone(),
        targets: BTreeMap::new(),
        throws,
        history: game.entries().iter().map(|entry| entry.to_wire()).collect(),
        numbers: Vec::new(),
        written: Vec::new(),
        check: false,
        // One possible next checker move, played by itself through `step`; or a roll that
        // can play nothing, whose `(no play)` is the whole turn.
        forced: match (needs, steps.as_slice(), turns) {
            (Some(Needed::Turn { .. }), [only], _) => Some(only.wire.clone()),
            (Some(Needed::Turn { .. }), [], [only]) if part.is_empty() => Some(only.to_string()),
            _ => None,
        },
        passed: None,
        outcome: game.outcome().map(|outcome| Outcome {
            winner: Some(seat(outcome.winner)),
            reason: match outcome.reason {
                WinReason::Single => "single",
                WinReason::Gammon => "gammon",
                WinReason::Backgammon => "backgammon",
                WinReason::DoubleDeclined => "doubleDeclined",
                WinReason::Resignation(_) => "resignation",
            }
            .to_string(),
            result: format!("{} points", outcome.points),
        }),
        board: Board {
            cells: (1..=POINTS as u8).map(|n| crate::Cell { x: n, y: 0, square: n.to_string() }).chain(Side::ALL.into_iter().map(|side| crate::Cell { x: bar_x(side), y: 0, square: "bar".to_string() })).collect(),
            geometry: info.geometry,
            files: info.files,
            ranks: info.ranks,
            chequered: info.chequered,
            pieces,
            highlights,
            off,
            cube: Some(CubeView {
                value: cube.value(),
                owner: cube.owner().map(|side| seat(side).index),
            }),
            dice: dice.clone(),
            used,
            labels,
            opening,
            ..Board::default()
        },
    }
}

/// The board as one line, for reading: points in White's numbering 1 to 24.
fn picture(game: &Game) -> String {
    let position = game.position();
    let points: Vec<String> = (0..POINTS)
        .map(|index| {
            let point = position.point_at(index);
            match point.owner() {
                Some(Side::White) => format!("W{}", point.count()),
                Some(Side::Black) => format!("B{}", point.count()),
                None => "-".to_string(),
            }
        })
        .collect();
    let cube = game.cube();
    format!(
        "{} bar:{}/{} off:{}/{} cube:{}{} {}",
        points.join(","),
        position.bar(Side::White),
        position.bar(Side::Black),
        position.off(Side::White),
        position.off(Side::Black),
        cube.value(),
        match cube.owner() {
            Some(Side::White) => "w",
            Some(Side::Black) => "b",
            None => "-",
        },
        if position.to_move() == Side::White {
            "w"
        } else {
            "b"
        }
    )
}
