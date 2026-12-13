//! Piece names (`family:code`) and edge labels, as `&'static str`.

/// A chess piece by its FEN letter (`N` White's knight, `n` Black's).
pub(crate) fn chess(c: char) -> &'static str {
    match c {
        'K' => "chess:wK",
        'Q' => "chess:wQ",
        'R' => "chess:wR",
        'B' => "chess:wB",
        'N' => "chess:wN",
        'P' => "chess:wP",
        'k' => "chess:bK",
        'q' => "chess:bQ",
        'r' => "chess:bR",
        'b' => "chess:bB",
        'n' => "chess:bN",
        'p' => "chess:bP",
        _ => "text:?",
    }
}

/// A xiangqi piece by its FEN letter (upper case Red's): `xiangqi:rC`, `xiangqi:bK`.
pub(crate) fn xiangqi(c: char) -> &'static str {
    match c {
        'K' => "xiangqi:rK",
        'A' => "xiangqi:rA",
        'B' => "xiangqi:rB",
        'N' => "xiangqi:rN",
        'R' => "xiangqi:rR",
        'C' => "xiangqi:rC",
        'P' => "xiangqi:rP",
        'k' => "xiangqi:bK",
        'a' => "xiangqi:bA",
        'b' => "xiangqi:bB",
        'n' => "xiangqi:bN",
        'r' => "xiangqi:bR",
        'c' => "xiangqi:bC",
        'p' => "xiangqi:bP",
        _ => "text:?",
    }
}

/// A draughts piece by its FEN letter (`M` a white man, `K` a white king, lower case black's).
pub(crate) fn draughts(c: char) -> &'static str {
    match c {
        'M' => "draughts:wM",
        'K' => "draughts:wK",
        'm' => "draughts:bM",
        'k' => "draughts:bK",
        _ => "text:?",
    }
}

/// A shogi piece: its kind (`R`, `B`, `G`, `S`, `N`, `L`, `P`, `K`), Sente's (upper case) or
/// Gote's (lower case), `+` before a promoted one, as SFEN writes it.
pub(crate) fn shogi(kind: char, sente: bool, promoted: bool) -> &'static str {
    const SENTE: [&str; 8] = ["shogi:R", "shogi:B", "shogi:G", "shogi:S", "shogi:N", "shogi:L", "shogi:P", "shogi:K"];
    const GOTE: [&str; 8] = ["shogi:r", "shogi:b", "shogi:g", "shogi:s", "shogi:n", "shogi:l", "shogi:p", "shogi:k"];
    const SENTE_UP: [&str; 6] = ["shogi:+R", "shogi:+B", "shogi:+S", "shogi:+N", "shogi:+L", "shogi:+P"];
    const GOTE_UP: [&str; 6] = ["shogi:+r", "shogi:+b", "shogi:+s", "shogi:+n", "shogi:+l", "shogi:+p"];
    let up = ['R', 'B', 'S', 'N', 'L', 'P'].iter().position(|&k| k == kind);
    if promoted && let Some(i) = up {
        return if sente { SENTE_UP[i] } else { GOTE_UP[i] };
    }
    match rules_shogi::record::KINDS.iter().position(|&k| k == kind) {
        Some(i) => if sente { SENTE[i] } else { GOTE[i] },
        None => "text:?",
    }
}

pub(crate) const GO_BLACK: &str = "go:b";
pub(crate) const GO_WHITE: &str = "go:w";

const LETTERS: [&str; 12] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
/// Go's columns: A to Z without I.
const GO_LETTERS: [&str; 25] = ["A", "B", "C", "D", "E", "F", "G", "H", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
const NUMBERS: [&str; 64] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "40", "41", "42", "43", "44", "45", "46", "47", "48", "49", "50", "51", "52", "53", "54", "55", "56", "57", "58", "59", "60", "61", "62", "63", "64",
];
const SHOGI_RANKS: [&str; 9] = ["一", "二", "三", "四", "五", "六", "七", "八", "九"];

/// The edge labels of a board `columns` × `rows`, unflipped: files left to right, ranks top to
/// bottom.
pub(crate) fn labels(family: crate::Family, columns: u8, rows: u8, files: &mut Vec<&'static str>, ranks: &mut Vec<&'static str>) {
    use crate::Family::*;
    files.clear();
    ranks.clear();
    let (c, r) = (columns as usize, rows as usize);
    match family {
        // a to h, 8 to 1; xiangqi as ICCS writes it, a to i and 9 to 0.
        Chess | Draughts => {
            files.extend(LETTERS.iter().take(c));
            ranks.extend(NUMBERS.iter().take(r).rev());
        }
        Xiangqi => {
            files.extend(LETTERS.iter().take(c));
            ranks.extend(["9", "8", "7", "6", "5", "4", "3", "2", "1", "0"].iter().take(r));
        }
        // 9 to 1 from the left, 一 to 九 from the top.
        Shogi => {
            files.extend(NUMBERS.iter().take(c).rev());
            ranks.extend(SHOGI_RANKS.iter().take(r));
        }
        // A to T without I; wider boards are numbered.
        Go => {
            if c <= GO_LETTERS.len() {
                files.extend(GO_LETTERS.iter().take(c));
            } else {
                files.extend(NUMBERS.iter().take(c));
            }
            ranks.extend(NUMBERS.iter().take(r).rev());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_labels() {
        assert_eq!((chess('N'), chess('p'), chess('x')), ("chess:wN", "chess:bP", "text:?"));
        assert_eq!((xiangqi('C'), xiangqi('k')), ("xiangqi:rC", "xiangqi:bK"));
        assert_eq!((shogi('R', true, true), shogi('G', false, false), shogi('G', true, true)), ("shogi:+R", "shogi:g", "shogi:G"));
        assert_eq!(draughts('K'), "draughts:wK");
        let (mut f, mut r) = (vec![], vec![]);
        labels(crate::Family::Shogi, 9, 9, &mut f, &mut r);
        assert_eq!((f[0], f[8], r[0], r[8]), ("9", "1", "一", "九"));
        labels(crate::Family::Go, 19, 19, &mut f, &mut r);
        assert_eq!((f[8], f[18], r[0], r[18]), ("J", "T", "19", "1"));
        labels(crate::Family::Chess, 8, 8, &mut f, &mut r);
        assert_eq!((f[7], r[0]), ("h", "8"));
    }
}
