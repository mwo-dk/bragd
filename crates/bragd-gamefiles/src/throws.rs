//! What the movetext of Senet (`crate::senet`) and the Royal Game of Ur (`crate::ur`) have in
//! common: turns of a number, a throw and its move, ended by a result. Each game spells its own
//! throws and moves and plays them by its own rules crate.

use crate::chess::lex::{Movetext, Tok};

/// The most turns (throws) of one game read.
pub const MAX_TURNS: usize = 50_000;

/// Why a game was not read to its end. `turn` counts throws from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The tag of this name has a value that cannot be used.
    Tag(String),
    /// The word is not what the movetext has there: a turn's number, a throw, a move or `--`.
    Unreadable { turn: u32, word: String },
    /// The rules refuse the throw or the move.
    Refused { turn: u32, word: String, why: Why },
    /// The movetext does not end in a result (`1-0`, `0-1`, `*`), or the result differs from the
    /// `Result` tag or from the board's winner.
    Result,
    /// More than `MAX_TURNS` turns.
    TooLong,
}

/// Why the rules refuse a throw or a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The game is over: every piece of one side is off the board.
    Over,
    /// A move where a throw is due, or a throw where a move is.
    OutOfTurn,
    /// A throw these dice cannot make, or a move the throw does not allow.
    Illegal,
}

/// The words of a movetext, comments left out. A variation is refused: this movetext has none.
pub(crate) fn words(text: &str) -> Result<Vec<&str>, Error> {
    let mut out = vec![];
    for tok in Movetext::new(text, false) {
        match tok {
            Tok::Word(_) if out.len() > MAX_TURNS * 3 => return Err(Error::TooLong),
            Tok::Word(w) => out.push(w),
            Tok::Open | Tok::Close => {
                let turn = out.iter().filter(|w| w.ends_with('.')).count() as u32;
                return Err(Error::Unreadable { turn, word: if tok == Tok::Open { "(" } else { ")" }.into() });
            }
            Tok::Comment(_) | Tok::Nag(_) => {}
        }
    }
    Ok(out)
}

/// The result ending `words`, checked against the `Result` tag: the result and the words before it.
pub(crate) fn result<'a>(words: &'a [&'a str], tag: Option<&str>) -> Result<(&'a str, &'a [&'a str]), Error> {
    match words.split_last() {
        Some((&r, rest)) if matches!(r, "1-0" | "0-1" | "*") && tag.is_none_or(|t| t.trim() == r) => Ok((r, rest)),
        _ => Err(Error::Result),
    }
}

/// Whether `result` agrees with the board's winner, if it has one (`true`: White).
pub(crate) fn won(white: Option<bool>, result: &str) -> Result<(), Error> {
    match white {
        Some(w) if result != if w { "1-0" } else { "0-1" } => Err(Error::Result),
        _ => Ok(()),
    }
}

/// A game's rules, as the movetext plays them: a throw, then the move it allows.
pub(crate) trait Play {
    type Turn;
    /// Plays the throw spelled `w`: whether a move is due now. `Err(None)`: `w` is no throw.
    fn throw(&mut self, w: &str) -> Result<bool, Option<Why>>;
    /// Ends the turn with the move spelled `w`, or none: the throw allowed none, or it is the
    /// game's last and its move not yet played. `Err(None)`: `w` is no move.
    fn play(&mut self, w: Option<&str>) -> Result<Self::Turn, Option<Why>>;
}

/// The turns of `words` (the result taken off), played into `out`: `1. 3: 12-15 2. 2: -- 3. 4:`.
pub(crate) fn turns<P: Play>(p: &mut P, words: &[&str], out: &mut Vec<P::Turn>) -> Result<(), Error> {
    let mut i = 0;
    while let Some(&number) = words.get(i) {
        if out.len() >= MAX_TURNS {
            return Err(Error::TooLong);
        }
        let turn = out.len() as u32 + 1;
        let bad = |w: &str| Error::Unreadable { turn, word: w.into() };
        let refused = |w: &str, e: Option<Why>| match e {
            Some(why) => Error::Refused { turn, word: w.into(), why },
            None => bad(w),
        };
        if number != format!("{turn}.") {
            return Err(bad(number));
        }
        let t = *words.get(i + 1).ok_or_else(|| bad(number))?;
        let due = p.throw(t.strip_suffix(':').ok_or_else(|| bad(t))?).map_err(|e| refused(t, e))?;
        i += 2;
        let chosen = match (due, words.get(i).copied()) {
            (true, Some(w)) => Some(w),
            // The game's last throw, its move not yet played.
            (true, None) => None,
            (false, Some("--")) => None,
            (false, w) => return Err(bad(w.unwrap_or(t))),
        };
        i += usize::from(words.get(i).is_some());
        out.push(p.play(chosen).map_err(|e| refused(chosen.unwrap_or(t), e))?);
    }
    Ok(())
}

/// The tag values of `tags` that a game's own reader uses, taken out: `names`, in that order.
/// One of them given twice is refused.
pub(crate) fn take<const N: usize>(tags: &mut Vec<(String, String)>, names: [&str; N]) -> Result<[Option<String>; N], Error> {
    let mut twice = None;
    let found = names.map(|n| {
        let mut value = None;
        tags.retain(|(k, v)| {
            if !k.eq_ignore_ascii_case(n) {
                return true;
            }
            if value.is_some() {
                twice = Some(n);
            }
            value.get_or_insert_with(|| v.clone());
            false
        });
        value
    });
    match twice {
        Some(n) => Err(Error::Tag(n.into())),
        None => Ok(found),
    }
}

/// A game written out: its tags, a blank line, its turns wrapped at 80 columns (a turn never
/// split), then its result.
pub(crate) fn write(tags: &[(String, String)], turns: impl Iterator<Item = String>, result: &str) -> String {
    let mut out = String::new();
    for (k, v) in tags {
        out.push_str(&format!("[{k} \"{}\"]\n", v.replace('\\', "\\\\").replace('"', "\\\"")));
    }
    out.push('\n');
    let mut line = 0;
    for t in turns.chain(std::iter::once(result.to_string())) {
        if line > 0 && line + 1 + t.len() > 80 {
            out.push('\n');
            line = 0;
        } else if line > 0 {
            out.push(' ');
            line += 1;
        }
        line += t.len();
        out.push_str(&t);
    }
    out.push('\n');
    out
}
