//! One game: its moves as a tree, the position shown, and the view of it.

use std::borrow::Cow;

use bragd_gamefiles::chess::{Format, pgn};
use bragd_gamefiles::go;
use rules_chess::{CastlingNotation, Move, Position};

use crate::{Arrow, Cell, Event, Family, Marks, View, Work, pieces};

/// A game open for viewing and playing. [`Game::apply`] takes an event; [`Game::view`] lends
/// what to draw.
#[derive(Clone, Debug)]
pub struct Game {
    record: Record,
    family: Family,
    /// The move shown (its node); `None`: the position before the first move.
    at: Option<u32>,
    /// The cell picked (its index unflipped, rows from the top; past the cells, a piece in
    /// hand), with the moves from it.
    picked: Option<u32>,
    /// The moves the last pick could mean, waiting on the answer to the view's question.
    pending: Vec<Pick>,
    /// The legal moves from the cell picked.
    from_picked: Vec<Pick>,
    /// The marks of the pieces in hand, as `View::hands` lists them (shogi).
    hand_marks: [Vec<Marks>; 2],
    view: View,
    work: Work,
}

#[derive(Clone, Debug)]
enum Record {
    /// Chess, shogi, xiangqi and draughts: the PGN-shaped tree, each move with its position.
    Tree(pgn::Game),
    /// Go: node 0 is the start (`at` `None`), with each move's label made once.
    Go(go::Game, Vec<String>),
}

/// A legal move of a family played by picking.
#[derive(Clone, Copy, Debug)]
enum Mv {
    Chess(Move),
    Shogi(rules_shogi::Move),
    Xiangqi(rules_xiangqi::Move),
    Draughts(rules_draughts::Move),
}

/// A legal move with the cell a pick starts it from (a piece in hand: its place after the
/// cells, as [`Event::Pick`] counts) and the cells a pick of its target may name (a castle:
/// the rook's square and the king's).
#[derive(Clone, Copy, Debug)]
struct Pick {
    mv: Mv,
    from: u32,
    to: [u32; 2],
}

fn family_of(format: Format) -> Family {
    match format {
        Format::Kif | Format::Csa => Family::Shogi,
        Format::Xiangqi => Family::Xiangqi,
        Format::Pdn => Family::Draughts,
        Format::Sgf => Family::Go,
        _ => Family::Chess,
    }
}

impl Game {
    /// The game in `text`, a file of `format` with one game (or the one a [`crate::Games`]
    /// read): PGN, PDN, xiangqi PGN or DhtmlXQ, KIF or CSA, or SGF (Go). Other formats read as
    /// PGN. Any bytes at all give a game; what cannot be read is left out.
    pub fn open(format: Format, text: &[u8]) -> Game {
        let family = family_of(format);
        let record = if family == Family::Go {
            let g = go::parse(text);
            let labels = (0..g.nodes.len() as u32).map(|n| g.move_text(n)).collect();
            Record::Go(g, labels)
        } else {
            let text = match format {
                Format::Kif | Format::Csa => Cow::Owned(bragd_gamefiles::shogi::decode(text)),
                _ => bragd_gamefiles::chess::scan::text(text),
            };
            let text = if format == Format::Xiangqi && bragd_gamefiles::xiangqi::is_dhtml(text.as_bytes()) {
                Cow::Owned(bragd_gamefiles::xiangqi::dhtml_to_pgn(&text))
            } else {
                text
            };
            Record::Tree(bragd_gamefiles::chess::parse(format, &text))
        };
        let mut game = Game { record, family, at: None, picked: None, pending: vec![], from_picked: vec![], hand_marks: Default::default(), view: View::default(), work: Work::default() };
        game.work.games_parsed = 1;
        game.work.moves_played = game.nodes() as u64;
        game.view.family = family;
        game.view.on = family.on();
        let (tags, result) = match &game.record {
            Record::Tree(g) => (g.tags.clone(), g.result.clone()),
            Record::Go(g, _) => {
                let i = &g.info;
                let pairs = [("Black", &i.black), ("White", &i.white), ("Event", &i.event), ("Date", &i.date), ("Komi", &i.komi), ("Handicap", &i.handicap)];
                let tags = pairs.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.clone())).collect();
                (tags, i.result.clone())
            }
        };
        (game.view.tags, game.view.result) = (tags, result);
        game.fill();
        game
    }

    /// What to draw now.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The work done so far: the game read, its moves played, and the user's.
    pub fn work(&self) -> Work {
        self.work
    }

    /// The family the game is of.
    pub fn family(&self) -> Family {
        self.family
    }

    /// Takes a user's event; true when the view changed.
    pub fn apply(&mut self, event: Event) -> bool {
        let before = (self.at, self.picked, self.pending.len(), self.view.flipped);
        let line = self.view.line.len() as i64;
        let step = self.view.step as i64;
        let go = |s: i64| s.clamp(0, line) as u32;
        match event {
            Event::Step(n) => self.go_step(go(step + n as i64)),
            Event::First => self.go_step(0),
            Event::Last => self.go_step(line as u32),
            Event::Go(s) => self.go_step(go(s as i64)),
            Event::Branch(i) => {
                if let Some(&n) = self.view.branches.get(i as usize) {
                    self.go_to(Some(n));
                }
            }
            Event::Flip => self.view.flipped = !self.view.flipped,
            Event::Pick(cell) => self.pick(self.unflip(cell)),
            Event::Answer(answer) => {
                let mv = answer.and_then(|i| self.pending.get(i as usize).copied());
                self.pending.clear();
                match mv {
                    Some(p) => self.play_mv(p.mv),
                    // Esc: back to the view before the pick, nothing picked.
                    None => {
                        self.picked = None;
                        self.from_picked.clear();
                    }
                }
            }
        }
        let changed = before != (self.at, self.picked, self.pending.len(), self.view.flipped);
        if changed {
            self.fill();
        }
        changed
    }

    /// The move node `n` as the file writes it (`Nf3`, `▲７六歩`), or as Go shows it (`37 ● Q16`).
    pub fn label(&self, n: u32) -> &str {
        match &self.record {
            Record::Tree(g) => g.nodes.get(n as usize).map_or("", |n| n.san.as_str()),
            Record::Go(_, labels) => labels.get(n as usize).map_or("", String::as_str),
        }
    }

    /// The position shown in its family's notation, for an engine: FEN (chess, xiangqi,
    /// draughts), SFEN (shogi), or SGF set-up properties (Go: `SZ[19]AB[dd]AW[pp]PL[W]`).
    pub fn position(&self) -> Cow<'_, str> {
        match &self.record {
            Record::Tree(g) => Cow::Borrowed(self.fen(g)),
            Record::Go(g, _) => {
                let p = g.position(self.at.unwrap_or(0));
                let mut s = if p.width == p.height { format!("SZ[{}]", p.width) } else { format!("SZ[{}:{}]", p.width, p.height) };
                let point = |i: usize| {
                    let (x, y) = ((i % p.width as usize) as u8, (i / p.width as usize) as u8);
                    let c = |v: u8| if v < 26 { (b'a' + v) as char } else { (b'A' + v - 26) as char };
                    format!("[{}{}]", c(x), c(y))
                };
                for (tag, stone) in [("AB", 1), ("AW", 2)] {
                    let points: String = p.stones.iter().enumerate().filter(|&(_, &v)| v == stone).map(|(i, _)| point(i)).collect();
                    if !points.is_empty() {
                        s.push_str(tag);
                        s.push_str(&points);
                    }
                }
                s.push_str(if p.black_next { "PL[B]" } else { "PL[W]" });
                Cow::Owned(s)
            }
        }
    }

    /// The marks of the pieces in hand, as [`View::hands`] lists them: [`Marks::PICKABLE`] on
    /// those the side to move can drop, [`Marks::SELECTED`] on the one picked. Shogi only;
    /// empty for the other families. A piece in hand is picked by [`Event::Pick`] of
    /// `view.cells.len() + i`, `i` counting the first player's hand and then the second's.
    pub fn hand_marks(&self) -> [&[Marks]; 2] {
        [&self.hand_marks[0], &self.hand_marks[1]]
    }

    /// Option `i` of the view's question as its family's notation writes the move: UCI
    /// (`a7a8n`), USI (`8h2b+`), ICCS (`h2e2`), or PDN with every square landed on
    /// (`30x21x14`), which tells two capture paths apart. `None` when there is no such option.
    pub fn option_text(&self, i: u32) -> Option<String> {
        self.pending.get(i as usize).and_then(|p| self.notation(p.mv))
    }

    /// Plays a move given in notation, as an engine gives it: UCI or SAN (chess), USI (shogi,
    /// `7g7f`, `8h2b+`, `B*5e`), ICCS (xiangqi, `h2e2`), PDN square numbers (draughts, `32-28`,
    /// `28x19x10`; a capture by its two ends only when one path fits), a point or `pass` (Go,
    /// `Q16`). False when it is no legal move here. Draughts is played in international,
    /// English and Brazilian draughts, the variants the rules know; others are shown only.
    pub fn play(&mut self, mv: &str) -> bool {
        let done = match self.family {
            Family::Chess => {
                let Some(b) = self.board() else { return false };
                let found = b.legal_moves().as_slice().iter().copied().find(|m| {
                    m.to_uci(CastlingNotation::KingDestination) == mv || m.to_uci(CastlingNotation::KingTakesRook) == mv
                });
                match found.or_else(|| pgn::san_move(&b, mv)) {
                    Some(m) => {
                        self.play_mv(Mv::Chess(m));
                        true
                    }
                    None => false,
                }
            }
            Family::Go => self.play_go(go_point(mv, self.go_size())),
            _ => {
                let t = mv.trim();
                let iccs = t.replace('-', "").to_ascii_lowercase();
                let found: Vec<Mv> = self
                    .legal(&self.view.hands)
                    .into_iter()
                    .map(|p| p.mv)
                    .filter(|&m| {
                        let Some(n) = self.notation(m) else { return false };
                        match m {
                            Mv::Xiangqi(_) => n == iccs,
                            // The two ends alone, as an engine may write a capture.
                            Mv::Draughts(_) => n == t || n.split_once(['-', 'x']).zip(n.rsplit_once(['-', 'x'])).is_some_and(|((a, _), (_, z))| t == format!("{a}{}{z}", if n.contains('x') { 'x' } else { '-' })),
                            _ => n == t,
                        }
                    })
                    .collect();
                match found[..] {
                    [m] => {
                        self.play_mv(m);
                        true
                    }
                    _ => false,
                }
            }
        };
        if done {
            self.fill();
        }
        done
    }

    /// The game written as PGN (PDN for draughts), with the moves played here as variations:
    /// for saving it. `None` for shogi and Go, whose files are not PGN.
    pub fn text(&self) -> Option<String> {
        let Record::Tree(g) = &self.record else { return None };
        if self.family == Family::Shogi {
            return None;
        }
        Some(write_pgn(g, &g.tags, |_, _, _| {}))
    }

    /// The line from the start to the position shown, alone, as PGN (PDN for draughts): the
    /// game's tags and those moves, with their comments and NAGs, without the other variations.
    /// For saving a line played. `None` for shogi and Go.
    pub fn line_text(&self) -> Option<String> {
        let Record::Tree(g) = &self.record else { return None };
        if self.family == Family::Shogi {
            return None;
        }
        let path = &self.view.line[..self.view.step as usize];
        let mut line = pgn::Game { tags: g.tags.clone(), start: g.start.clone(), comment: g.comment.clone(), result: "*".into(), ..Default::default() };
        for (i, &n) in path.iter().enumerate() {
            let mut node = g.nodes[n as usize].clone();
            node.parent = i.checked_sub(1).map(|p| p as u32);
            node.children = if i + 1 < path.len() { vec![i as u32 + 1] } else { vec![] };
            node.depth = 0;
            line.nodes.push(node);
        }
        if !path.is_empty() {
            line.roots.push(0);
        }
        if let Some(r) = line.tags.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case("Result")) {
            r.1 = "*".into();
        }
        Some(write_pgn(&line, &line.tags, |_, _, _| {}))
    }

    /// The game's moves as read (chess, shogi, xiangqi, draughts), with the moves played here
    /// added as variations: each node's SAN, NAGs, comments before and after it, parent and
    /// children, and the roots; `pgn::Game::layout` writes them out with the variations and
    /// comments inline. Node numbers are those of [`View::line`] and [`View::branches`].
    /// `None` for Go.
    pub fn tree(&self) -> Option<&pgn::Game> {
        match &self.record {
            Record::Tree(g) => Some(g),
            Record::Go(..) => None,
        }
    }

    /// A Go game's nodes, as `tree` gives the others': node 0 is the start. `None` for the
    /// other families.
    pub fn go_tree(&self) -> Option<&go::Game> {
        match &self.record {
            Record::Go(g, _) => Some(g),
            Record::Tree(_) => None,
        }
    }

    // ------------------------------------------------------------ the tree

    fn nodes(&self) -> usize {
        match &self.record {
            Record::Tree(g) => g.nodes.len(),
            Record::Go(g, _) => g.nodes.len().saturating_sub(1),
        }
    }

    fn children(&self, at: Option<u32>) -> &[u32] {
        match (&self.record, at) {
            (Record::Tree(g), None) => &g.roots,
            (Record::Tree(g), Some(n)) => g.nodes.get(n as usize).map_or(&[], |n| &n.children),
            (Record::Go(g, _), at) => g.nodes.get(at.unwrap_or(0) as usize).map_or(&[], |n| &n.children),
        }
    }

    fn parent(&self, n: u32) -> Option<u32> {
        match &self.record {
            Record::Tree(g) => g.nodes.get(n as usize).and_then(|n| n.parent),
            Record::Go(g, _) => g.nodes.get(n as usize).and_then(|n| n.parent).filter(|&p| p != 0),
        }
    }

    fn go_step(&mut self, s: u32) {
        let n = if s == 0 { None } else { self.view.line.get(s as usize - 1).copied() };
        self.go_to(n);
    }

    fn go_to(&mut self, n: Option<u32>) {
        if n != self.at {
            self.at = n;
            self.picked = None;
            self.pending.clear();
            self.from_picked.clear();
        }
    }

    /// A move from the position shown: the child that is the same move, else a new one.
    fn add_child(&mut self, same: impl Fn(&Record, u32) -> bool, make: impl FnOnce(&mut Record, Option<u32>, u32) -> u32) {
        if let Some(&c) = self.children(self.at).iter().find(|&&c| same(&self.record, c)) {
            self.go_to(Some(c));
            return;
        }
        let siblings = self.children(self.at).len() as u32;
        let at = self.at;
        let n = make(&mut self.record, at, siblings);
        self.work.moves_played += 1;
        self.go_to(Some(n));
    }

    fn depth(&self, at: Option<u32>, siblings: u32) -> u32 {
        let base = match (&self.record, at) {
            (Record::Tree(g), Some(n)) => g.nodes[n as usize].depth,
            (Record::Go(g, _), Some(n)) => g.nodes[n as usize].depth,
            _ => 0,
        };
        base + (siblings > 0) as u32
    }

    // ------------------------------------------------------------ chess

    fn fen<'a>(&self, g: &'a pgn::Game) -> &'a str {
        match self.at {
            None => &g.start,
            Some(n) => g.nodes.get(n as usize).and_then(|n| n.fen.as_deref()).unwrap_or(""),
        }
    }

    fn board(&self) -> Option<Position> {
        let Record::Tree(g) = &self.record else { return None };
        pgn::board(self.fen(g))
    }

    /// A move from the position shown, as a node of the tree: the child that is the same move
    /// (the same text, or the same cells and position after), else a new one.
    fn add_tree(&mut self, san: String, fen: String, from: Option<u8>, to: Option<u8>, white: bool, number: u32) {
        let depth = self.depth(self.at, self.children(self.at).len() as u32);
        self.add_child(
            |r, c| matches!(r, Record::Tree(g) if { let n = &g.nodes[c as usize]; n.san == san || (n.from, n.to, n.fen.as_deref()) == (from, to, Some(fen.as_str())) }),
            |r, at, _| {
                let Record::Tree(g) = r else { unreachable!("only a tree is played by add_tree") };
                let n = g.nodes.len() as u32;
                g.nodes.push(pgn::Node { san: san.clone(), parent: at, fen: Some(fen.clone()), from, to, white, number, depth, ..Default::default() });
                match at {
                    Some(p) => g.nodes[p as usize].children.push(n),
                    None => g.roots.push(n),
                }
                n
            },
        );
    }

    /// The number of a move from the position shown, where the file counts moves by pairs
    /// (xiangqi, draughts): a sibling's, else the move before's, one on when that was the
    /// second player's.
    fn pair_number(&self) -> u32 {
        let Record::Tree(g) = &self.record else { return 1 };
        if let Some(&c) = self.children(self.at).first() {
            return g.nodes[c as usize].number;
        }
        self.at.map_or(1, |n| {
            let n = &g.nodes[n as usize];
            n.number + !n.white as u32
        })
    }

    fn play_mv(&mut self, mv: Mv) {
        let Record::Tree(g) = &self.record else { return };
        let fen = self.fen(g).to_string();
        match mv {
            Mv::Chess(mv) => {
                let Some(b) = pgn::board(&fen) else { return };
                let after = b.make_move(mv);
                let (white, number) = (b.side_to_move() == rules_chess::Color::White, b.fullmove_number());
                self.add_tree(pgn::san(&b, mv), pgn::fen(&after), Some(mv.from().index()), Some(shown_to(mv)), white, number);
            }
            Mv::Shogi(mv) => {
                use bragd_gamefiles::shogi::{Board, Piece, written};
                let Some(before) = Board::from_sfen(&fen) else { return };
                let (from, to, promote) = match mv {
                    rules_shogi::Move::Board { from, to, promote } => (Some(shogi_cell(from) as usize), shogi_cell(to) as usize, promote),
                    rules_shogi::Move::Drop { to, .. } => (None, shogi_cell(to) as usize, false),
                };
                let piece = match (from, mv) {
                    (Some(f), _) => before.cells[f],
                    (None, rules_shogi::Move::Drop { role, .. }) => role.letter().chars().next().map(|kind| Piece { kind, sente: before.sente, promoted: false }),
                    _ => None,
                };
                let Some(piece) = piece else { return };
                let promote = promote && !piece.promoted;
                let Some(after) = before.play(from, to, piece.kind, promote) else { return };
                let same = self.at.is_some_and(|n| g.nodes[n as usize].to == Some(to as u8));
                let number = self.at.map_or(1, |n| g.nodes[n as usize].number + 1);
                self.add_tree(written(before.sente, to, same, piece, from.is_none(), promote), after.sfen(), from.map(|f| f as u8), Some(to as u8), true, number);
            }
            Mv::Xiangqi(mv) => {
                let Some(p) = rules_xiangqi::Position::from_fen_lenient(&fen) else { return };
                let red = p.to_move() == rules_xiangqi::Side::Red;
                let number = self.pair_number();
                self.add_tree(iccs(mv), p.make_move(mv).to_short_fen(), Some(xiangqi_cell(mv.from) as u8), Some(xiangqi_cell(mv.to) as u8), red, number);
            }
            Mv::Draughts(mv) => {
                let Some((before, path)) = self.draughts_path(mv) else { return };
                let Some(text) = self.notation(Mv::Draughts(mv)) else { return };
                let Some((after, from, to)) = before.play(&path, mv.is_capture(), &bragd_gamefiles::draughts::Captures::new()) else { return };
                let first = before.white != before.v.black_first;
                let number = self.pair_number();
                self.add_tree(text, after.fen(), Some(from as u8), Some(to as u8), first, number);
            }
        }
    }

    fn pick(&mut self, cell: u32) {
        if self.family == Family::Go {
            let w = self.go_size().0 as u32;
            if w > 0 {
                self.play_go(Some(Some(((cell % w) as u8, (cell / w) as u8))));
            }
            return;
        }
        if self.picked.is_some() {
            let moves: Vec<Pick> = self.from_picked.iter().copied().filter(|p| p.to.contains(&cell)).collect();
            if moves.len() == 1 {
                self.play_mv(moves[0].mv);
                return;
            }
            if !moves.is_empty() {
                // A question: which piece a pawn promotes to (the queen first), whether a shogi
                // piece promotes (yes first), or which capture path. The pick stays until it is
                // answered.
                self.pending = moves;
                self.pending.sort_by(|a, b| match (a.mv, b.mv) {
                    (Mv::Chess(a), Mv::Chess(b)) => b.promotion_role().cmp(&a.promotion_role()),
                    (Mv::Shogi(rules_shogi::Move::Board { promote: a, .. }), Mv::Shogi(rules_shogi::Move::Board { promote: b, .. })) => b.cmp(&a),
                    _ => std::cmp::Ordering::Equal,
                });
                return;
            }
        }
        let legal = self.legal(&self.view.hands);
        self.from_picked.clear();
        self.from_picked.extend(legal.into_iter().filter(|p| p.from == cell));
        self.picked = (!self.from_picked.is_empty() && self.picked != Some(cell)).then_some(cell);
        if self.picked.is_none() {
            self.from_picked.clear();
        }
    }

    /// The legal moves at the position shown, from the family's rules crate. `hands` are the
    /// view's, which number the pieces in hand.
    fn legal(&self, hands: &[Vec<(&'static str, u8)>; 2]) -> Vec<Pick> {
        let Record::Tree(g) = &self.record else { return vec![] };
        let fen = self.fen(g);
        match self.family {
            Family::Chess => {
                let Some(b) = pgn::board(fen) else { return vec![] };
                let cell = |s: u8| ((7 - s / 8) * 8 + s % 8) as u32;
                b.legal_moves().as_slice().iter().map(|&m| Pick { mv: Mv::Chess(m), from: cell(m.from().index()), to: [cell(m.to().index()), cell(shown_to(m))] }).collect()
            }
            Family::Shogi => {
                let Some(p) = rules_shogi::Position::from_sfen(fen) else { return vec![] };
                let side = p.to_move().index();
                p.legal_moves()
                    .into_iter()
                    .filter_map(|m| {
                        let from = match m {
                            rules_shogi::Move::Board { from, .. } => shogi_cell(from),
                            rules_shogi::Move::Drop { role, .. } => {
                                let name = pieces::shogi(role.letter().chars().next()?, side == 0, false);
                                let i = hands[side].iter().position(|h| h.0 == name)?;
                                81 + (i + if side == 1 { hands[0].len() } else { 0 }) as u32
                            }
                        };
                        let to = shogi_cell(m.to());
                        Some(Pick { mv: Mv::Shogi(m), from, to: [to, to] })
                    })
                    .collect()
            }
            Family::Xiangqi => {
                let Some(p) = rules_xiangqi::Position::from_fen_lenient(fen) else { return vec![] };
                p.legal_moves().into_iter().filter(|m| !m.is_pass()).map(|m| Pick { mv: Mv::Xiangqi(m), from: xiangqi_cell(m.from), to: [xiangqi_cell(m.to); 2] }).collect()
            }
            Family::Draughts => {
                let Some((rules, p)) = self.draughts(fen) else { return vec![] };
                let cell = |s| draughts_cell(rules.geometry, s);
                p.legal_moves(&rules).into_iter().map(|m| Pick { mv: Mv::Draughts(m), from: cell(m.from), to: [cell(m.to); 2] }).collect()
            }
            Family::Go => vec![],
        }
    }

    /// A draughts position for the rules: the variant of the game, when it is one the rules
    /// know (international, English, Brazilian), with the pieces of `fen`.
    fn draughts(&self, fen: &str) -> Option<(rules_draughts::Ruleset, rules_draughts::Position)> {
        use rules_draughts::{Bitboard, Side};
        let Record::Tree(g) = &self.record else { return None };
        let v = bragd_gamefiles::draughts::variant(g);
        let rules = match (v.kind, v.width, v.height) {
            (20, 10, 10) => rules_draughts::INTERNATIONAL,
            (21, 8, 8) => rules_draughts::ENGLISH,
            (26, 8, 8) => rules_draughts::BRAZILIAN,
            _ => return None,
        };
        let side = rules.geometry.side as usize;
        let rows = bragd_gamefiles::draughts::cells(fen);
        if rows.len() != side {
            return None;
        }
        let (mut white, mut black, mut kings) = (Bitboard::EMPTY, Bitboard::EMPTY, Bitboard::EMPTY);
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.iter().enumerate() {
                let Some(c) = *c else { continue };
                let sq = rules.geometry.at(x as i16, (side - 1 - y) as i16)?;
                match c {
                    'M' | 'K' => white = white.with(sq),
                    _ => black = black.with(sq),
                }
                if c.eq_ignore_ascii_case(&'K') {
                    kings = kings.with(sq);
                }
            }
        }
        let to_move = if fen.ends_with(" b") { Side::Black } else { Side::White };
        Some((rules, rules_draughts::Position::from_pieces(rules.geometry, white, black, kings, to_move)))
    }

    /// The board a draughts move is played on as the file's reader plays it, and the cells
    /// the move lands on, from its start (a capture: the path that takes what it takes).
    fn draughts_path(&self, mv: rules_draughts::Move) -> Option<(bragd_gamefiles::draughts::Board, Vec<usize>)> {
        use bragd_gamefiles::draughts::{BK, BM, Board, WK, WM};
        let Record::Tree(g) = &self.record else { return None };
        let fen = self.fen(g);
        let (rules, _) = self.draughts(fen)?;
        let v = bragd_gamefiles::draughts::variant(g);
        let codes = |c: &Option<char>| match c {
            Some('M') => WM,
            Some('K') => WK,
            Some('m') => BM,
            Some('k') => BK,
            _ => 0,
        };
        let cells: Vec<u8> = bragd_gamefiles::draughts::cells(fen).iter().flat_map(|row| row.iter().map(codes).chain(std::iter::repeat(0)).take(v.width as usize)).collect();
        let board = Board { v, cells, white: !fen.ends_with(" b"), number: 1 };
        let cell = |s| draughts_cell(rules.geometry, s) as usize;
        let (from, to) = (cell(mv.from), cell(mv.to));
        if !mv.is_capture() {
            return Some((board, vec![from, to]));
        }
        let mut taken: Vec<usize> = mv.captured.into_iter().map(cell).collect();
        taken.sort_unstable();
        let budget = std::cell::Cell::new(bragd_gamefiles::draughts::MAX_SEARCH);
        let path = board.captures(from, &budget)?.into_iter().find_map(|(path, mut t)| {
            t.sort_unstable();
            (path.last() == Some(&to) && t == taken).then_some(path)
        })?;
        Some((board, path))
    }

    /// A move as its family's notation writes it (see [`Game::option_text`]).
    fn notation(&self, mv: Mv) -> Option<String> {
        Some(match mv {
            Mv::Chess(m) => m.to_uci(CastlingNotation::KingDestination),
            Mv::Shogi(m) => m.to_usi(),
            Mv::Xiangqi(m) => iccs(m),
            Mv::Draughts(m) => {
                let (b, path) = self.draughts_path(m)?;
                let w = b.v.width as usize;
                let numbers: Vec<String> = path.iter().map(|&c| bragd_gamefiles::draughts::square_number(w, c % w, c / w).map_or(String::new(), |n| n.to_string())).collect();
                numbers.join(if m.is_capture() { "x" } else { "-" })
            }
        })
    }

    /// The piece an option of the question names: the promoted piece, or the moving piece as
    /// it stands after the move.
    fn option_name(&self, mv: Mv, white: bool) -> &'static str {
        match mv {
            Mv::Chess(m) => {
                let letter = m.promotion_role().and_then(|r| r.letter()).unwrap_or('Q');
                pieces::chess(if white { letter } else { letter.to_ascii_lowercase() })
            }
            Mv::Shogi(rules_shogi::Move::Board { from, promote, .. }) => {
                let Record::Tree(g) = &self.record else { return "text:?" };
                match bragd_gamefiles::shogi::Board::from_sfen(self.fen(g)).and_then(|b| b.cells[shogi_cell(from) as usize]) {
                    Some(p) => pieces::shogi(p.kind, p.sente, p.promoted || promote),
                    None => "text:?",
                }
            }
            Mv::Draughts(m) => {
                let Record::Tree(g) = &self.record else { return "text:?" };
                match self.draughts(self.fen(g)) {
                    Some((_, p)) => {
                        let after = p.play(m);
                        let w = after.side_at(m.to) == Some(rules_draughts::Side::White);
                        pieces::draughts(match (w, after.is_king(m.to)) {
                            (true, true) => 'K',
                            (true, false) => 'M',
                            (false, true) => 'k',
                            (false, false) => 'm',
                        })
                    }
                    None => "text:?",
                }
            }
            _ => "text:?",
        }
    }

    // ------------------------------------------------------------ Go

    fn go_size(&self) -> (u8, u8) {
        match &self.record {
            Record::Go(g, _) => (g.info.width, g.info.height),
            _ => (0, 0),
        }
    }

    /// A stone at a point (`Some(None)`: a pass) by the side to play. False when the point is
    /// taken, the stone would have no liberty, or it retakes a ko at once.
    fn play_go(&mut self, at: Option<Option<(u8, u8)>>) -> bool {
        let Some(at) = at else { return false };
        let Record::Go(g, _) = &self.record else { return false };
        let p = g.position(self.at.unwrap_or(0));
        if let Some((x, y)) = at {
            if x >= p.width || y >= p.height || p.at(x, y) != 0 {
                return false;
            }
            let mut r = rules_go::record::Record::new(p.width, p.height);
            r.stones.copy_from_slice(&p.stones);
            r.play(p.black_next, x, y);
            if r.stones[y as usize * p.width as usize + x as usize] == 0 {
                return false;
            }
            // The board as it was before the other side's last move: a ko taken back.
            if let Some(n) = self.at
                && g.nodes[n as usize].mv.is_some()
                && g.nodes[n as usize].parent.is_some_and(|q| g.position(q).stones == r.stones)
            {
                return false;
            }
        }
        let black = p.black_next;
        let number = p.number + 1;
        let depth = self.depth(self.at, self.children(self.at).len() as u32);
        let mv = go::Move { black, at };
        self.add_child(
            |r, c| matches!(r, Record::Go(g, _) if g.nodes[c as usize].mv == Some(mv)),
            |r, at, _| {
                let Record::Go(g, labels) = r else { unreachable!("a Go game is Go") };
                let parent = at.unwrap_or(0);
                let n = g.nodes.len() as u32;
                let mut node = go::Node::default();
                (node.parent, node.mv, node.number, node.depth) = (Some(parent), Some(mv), number, depth);
                g.nodes.push(node);
                g.nodes[parent as usize].children.push(n);
                labels.push(g.move_text(n));
                n
            },
        );
        true
    }

    // ------------------------------------------------------------ the view

    fn unflip(&self, cell: u32) -> u32 {
        let n = self.view.cells.len() as u32;
        if self.view.flipped && cell < n { n - 1 - cell } else { cell }
    }

    /// The view made again from the game: its buffers emptied and filled.
    fn fill(&mut self) {
        let mut v = std::mem::take(&mut self.view);
        v.line.clear();
        let mut n = self.at;
        while let Some(i) = n {
            v.line.push(i);
            n = self.parent(i);
        }
        v.line.reverse();
        v.step = v.line.len() as u32;
        let mut end = self.at;
        while let Some(&c) = self.children(end).first() {
            v.line.push(c);
            end = Some(c);
        }
        v.branches.clear();
        if self.children(self.at).len() > 1 {
            v.branches.extend_from_slice(self.children(self.at));
        }
        v.comment.clear();
        v.options.clear();
        v.cells.clear();
        v.marks_drawn.clear();
        for h in &mut v.hands {
            h.clear();
        }
        match &self.record {
            Record::Tree(g) => {
                v.comment.push_str(match self.at {
                    None => &g.comment,
                    Some(n) => &g.nodes[n as usize].after,
                });
                if self.family == Family::Chess {
                    let marks = match self.at {
                        None => &g.marks,
                        Some(n) => &g.nodes[n as usize].marks,
                    };
                    let cell = |s: u8| ((7 - s / 8) * 8 + s % 8) as u32;
                    v.marks_drawn.extend(marks.iter().filter(|m| m.from < 64 && m.to < 64).map(|m| Arrow { from: cell(m.from), to: cell(m.to), colour: m.colour }));
                }
                let last = self.at.map(|n| (g.nodes[n as usize].from, g.nodes[n as usize].to));
                self.tree_cells(&mut v, self.fen(g), last);
            }
            Record::Go(g, _) => {
                let p = g.position(self.at.unwrap_or(0));
                v.comment.push_str(&g.nodes[self.at.unwrap_or(0) as usize].comment);
                (v.columns, v.rows) = (p.width, p.height);
                v.cells.extend(p.stones.iter().map(|&s| Cell { piece: [None, Some(pieces::GO_BLACK), Some(pieces::GO_WHITE)].get(s as usize).copied().flatten(), marks: Marks::default() }));
                if let Some((x, y)) = p.last
                    && let Some(c) = v.cells.get_mut(y as usize * p.width as usize + x as usize)
                {
                    c.marks.0 |= Marks::LAST;
                }
                // Every empty point is a move to try; the pick says whether it is legal.
                for c in v.cells.iter_mut().filter(|c| c.piece.is_none()) {
                    c.marks.0 |= Marks::PICKABLE;
                }
            }
        }
        let white = self.board().is_none_or(|b| b.side_to_move() == rules_chess::Color::White);
        v.options.extend(self.pending.iter().map(|p| self.option_name(p.mv, white)));
        // What a pick may start with, the pick, and where it goes.
        let n = v.cells.len() as u32;
        let starts: Vec<u32> = if matches!(self.record, Record::Go(..)) { vec![] } else { self.legal(&v.hands).iter().map(|p| p.from).collect() };
        let targets: Vec<u32> = self.from_picked.iter().map(|p| p.to[1]).collect();
        let hand_marks = &mut self.hand_marks;
        for (h, hand) in hand_marks.iter_mut().zip(&v.hands) {
            h.clear();
            h.resize(hand.len(), Marks::default());
        }
        let first = v.hands[0].len() as u32;
        let mut mark = |v: &mut View, i: u32, flag: u8| {
            let c = match i.checked_sub(n) {
                None => v.cells.get_mut(i as usize).map(|c| &mut c.marks),
                Some(k) if k < first => hand_marks[0].get_mut(k as usize),
                Some(k) => hand_marks[1].get_mut((k - first) as usize),
            };
            if let Some(c) = c {
                c.0 |= flag;
            }
        };
        for s in starts {
            mark(&mut v, s, Marks::PICKABLE);
        }
        if let Some(p) = self.picked {
            mark(&mut v, p, Marks::SELECTED);
            for t in targets {
                mark(&mut v, t, Marks::TARGET);
            }
        }
        pieces::labels(self.family, v.columns, v.rows, &mut v.files, &mut v.ranks);
        if v.flipped {
            let n = v.cells.len() as u32;
            for a in &mut v.marks_drawn {
                (a.from, a.to) = (n - 1 - a.from, n - 1 - a.to);
            }
            v.cells.reverse();
            v.files.reverse();
            v.ranks.reverse();
        }
        self.view = v;
    }

    /// The cells of a chess, shogi, xiangqi or draughts position, with the last move's marks
    /// (`last`: its from and to as the family's reader numbers them) and the pick's.
    fn tree_cells(&self, v: &mut View, fen: &str, last: Option<(Option<u8>, Option<u8>)>) {
        let mark = |v: &mut View, i: usize, flag: u8| {
            if let Some(c) = v.cells.get_mut(i) {
                c.marks.0 |= flag;
            }
        };
        let empty = Cell::default();
        match self.family {
            Family::Chess => {
                (v.columns, v.rows) = (8, 8);
                let sq = bragd_gamefiles::chess::squares(fen);
                // Rows from the top: rank 8 first.
                v.cells.extend((0..64).map(|i| Cell { piece: sq[(7 - i / 8) * 8 + i % 8].map(pieces::chess), marks: Marks::default() }));
                let cell = |s: u8| ((7 - s / 8) * 8 + s % 8) as usize;
                if let Some((from, to)) = last {
                    for s in [from, to].into_iter().flatten().filter(|&s| s < 64) {
                        mark(v, cell(s), Marks::LAST);
                    }
                }
                if let Some(b) = pgn::board(fen)
                    && b.is_check()
                {
                    mark(v, cell(b.king_square(b.side_to_move()).index()), Marks::CHECK);
                }
            }
            Family::Xiangqi => {
                (v.columns, v.rows) = (9, 10);
                v.cells.extend(bragd_gamefiles::xiangqi::cells(fen).into_iter().map(|c| Cell { piece: c.map(pieces::xiangqi), marks: Marks::default() }));
                v.cells.resize(90, empty);
            }
            Family::Draughts => {
                let rows = bragd_gamefiles::draughts::cells(fen);
                let w = rows.iter().map(Vec::len).max().unwrap_or(0);
                (v.columns, v.rows) = (w as u8, rows.len() as u8);
                for row in &rows {
                    v.cells.extend(row.iter().map(|c| Cell { piece: c.map(pieces::draughts), marks: Marks::default() }));
                    v.cells.extend(std::iter::repeat_n(empty, w - row.len()));
                }
            }
            Family::Shogi => {
                (v.columns, v.rows) = (9, 9);
                match rules_shogi::record::Board::from_sfen(fen) {
                    Some(b) => {
                        v.cells.extend(b.cells.iter().map(|c| Cell { piece: c.map(|p| pieces::shogi(p.kind, p.sente, p.promoted)), marks: Marks::default() }));
                        for (side, hand) in v.hands.iter_mut().enumerate() {
                            for (k, &n) in b.hands[side].iter().enumerate().filter(|(_, n)| **n > 0) {
                                hand.push((pieces::shogi(rules_shogi::record::KINDS[k], side == 0, false), n));
                            }
                        }
                    }
                    None => v.cells.resize(81, empty),
                }
            }
            Family::Go => {}
        }
        if self.family != Family::Chess
            && let Some((from, to)) = last
        {
            for c in [from, to].into_iter().flatten() {
                mark(v, c as usize, Marks::LAST);
            }
        }
    }
}

/// Where a move is shown to go: a castle to the king's square (g1, c1), not the rook's.
pub(crate) fn shown_to(m: Move) -> u8 {
    use rules_chess::MoveKind::*;
    let white = m.from().rank() == 0;
    match m.kind() {
        KingsideCastle | QueensideCastle => {
            let side = if m.kind() == KingsideCastle { rules_chess::Side::Kingside } else { rules_chess::Side::Queenside };
            side.king_destination(if white { rules_chess::Color::White } else { rules_chess::Color::Black }).index()
        }
        _ => m.to().index(),
    }
}

/// A shogi square's cell: rows from the top (Gote's side), file 9 on the left.
fn shogi_cell(s: rules_shogi::Square) -> u32 {
    (s.file() as u32) + (8 - s.rank() as u32) * 9
}

/// A xiangqi point's cell: rows from the top (Black's side).
fn xiangqi_cell(p: rules_xiangqi::Point) -> u32 {
    p.file() as u32 + (9 - p.rank() as u32) * 9
}

/// A xiangqi move in ICCS, as engines and game files write it: files `a` to `i`, ranks `0`
/// to `9` from Red's side (`h2e2`).
fn iccs(m: rules_xiangqi::Move) -> String {
    let at = |p: rules_xiangqi::Point| format!("{}{}", (b'a' + p.file()) as char, p.rank());
    format!("{}{}", at(m.from), at(m.to))
}

/// A draughts square's cell: `x + y × side`, rows from the top.
fn draughts_cell(geometry: rules_draughts::Geometry, s: rules_draughts::Square) -> u32 {
    let (file, rank) = geometry.file_rank(s);
    file as u32 + (geometry.side - 1 - rank) as u32 * geometry.side as u32
}

/// A Go point as GTP writes it (`Q16`, columns without I, rows from the bottom), or `pass`
/// (`Some(None)`); `None` when it is neither.
fn go_point(s: &str, (w, h): (u8, u8)) -> Option<Option<(u8, u8)>> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("pass") {
        return Some(None);
    }
    let c = s.chars().next()?.to_ascii_uppercase();
    let x = match c {
        'A'..='H' => c as u8 - b'A',
        'J'..='Z' => c as u8 - b'A' - 1,
        _ => return None,
    };
    let row: u8 = s[1..].parse().ok()?;
    (x < w && (1..=h).contains(&row)).then(|| Some((x, h - row)))
}

/// A game as PGN: its tags, its moves with comments, NAGs and variations, its result.
/// The tag pairs as PGN writes them, each on its line, then the empty line before the moves.
pub(crate) fn tag_text(tags: &[(String, String)]) -> String {
    let mut out = String::new();
    for (k, v) in tags {
        out.push_str(&format!("[{k} \"{}\"]\n", v.replace('\\', "\\\\").replace('"', "\\\"")));
    }
    out.push('\n');
    out
}

/// `words` appended to `out` in lines of under 80 characters, with no space inside brackets.
pub(crate) fn wrap(out: &mut String, words: Vec<String>) {
    let mut line = String::new();
    for w in words {
        if !line.is_empty() && line.len() + w.len() >= 80 {
            out.push_str(&line);
            out.push('\n');
            line.clear();
        }
        if !line.is_empty() && !line.ends_with('(') && w != ")" {
            line.push(' ');
        }
        line.push_str(&w);
    }
    out.push_str(&line);
    out.push('\n');
}

/// `g` as PGN with the tags `tags`. `extra` is called at each move with its node, its word (the
/// SAN and NAGs, to add to) and the words so far, to put more after it.
pub(crate) fn write_pgn(g: &pgn::Game, tags: &[(String, String)], mut extra: impl FnMut(u32, &mut String, &mut Vec<String>)) -> String {
    let mut out = tag_text(tags);
    let mut words: Vec<String> = vec![];
    for t in g.layout() {
        match t {
            pgn::Token::Move { node, number } => {
                let n = &g.nodes[node as usize];
                if let Some(num) = number {
                    words.push(num.replace('…', "..."));
                }
                let mut w = n.san.clone();
                for &nag in &n.nags {
                    w.push_str(&format!(" ${nag}"));
                }
                let at = words.len();
                words.push(String::new());
                extra(node, &mut w, &mut words);
                words[at] = w;
            }
            pgn::Token::Comment { text } => words.push(format!("{{{}}}", text.replace('}', ")"))),
            pgn::Token::Open { .. } => words.push("(".into()),
            pgn::Token::Close { .. } => words.push(")".into()),
            pgn::Token::Result { text } => words.push(text),
        }
    }
    wrap(&mut out, words);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PGN: &str = "[White \"Morphy\"]\n[Black \"Duke\"]\n[Result \"1-0\"]\n\n{Paris} 1. e4 e5 {open} 2. Nf3 (2. f4 exf4) d6 1-0\n";

    fn chess(text: &str) -> Game {
        Game::open(Format::Pgn, text.as_bytes())
    }

    /// The cell of a square named as `e4`, unflipped (rows from the top).
    fn at(sq: &str) -> u32 {
        let b = sq.as_bytes();
        (b'8' - b[1]) as u32 * 8 + (b[0] - b'a') as u32
    }

    fn marked(v: &View, flag: u8) -> Vec<u32> {
        (0..v.cells.len() as u32).filter(|&i| v.cells[i as usize].marks.has(flag)).collect()
    }

    #[test]
    fn steps_through_a_game_and_its_variation() {
        let mut g = chess(PGN);
        let v = g.view();
        assert_eq!((v.family, v.on, v.columns, v.rows, v.step, v.line.len()), (Family::Chess, crate::On::Cells, 8, 8, 0, 4));
        assert_eq!((v.comment.as_str(), v.result.as_str(), v.tags[0].1.as_str()), ("Paris", "1-0", "Morphy"));
        assert_eq!((v.cells[at("e1") as usize].piece, v.cells[at("d8") as usize].piece), (Some("chess:wK"), Some("chess:bQ")));
        assert_eq!((v.files[0], v.ranks[0]), ("a", "8"));
        assert!(g.apply(Event::Step(2)));
        let v = g.view();
        assert_eq!((v.step, v.comment.as_str(), g.label(v.line[1])), (2, "open", "e5"));
        assert_eq!(marked(v, Marks::LAST), [at("e7"), at("e5")]);
        assert_eq!(v.branches.iter().map(|&n| g.label(n)).collect::<Vec<_>>(), ["Nf3", "f4"]);
        assert!(g.apply(Event::Branch(1)));
        let v = g.view();
        assert_eq!(v.line.iter().map(|&n| g.label(n)).collect::<Vec<_>>(), ["e4", "e5", "f4", "exf4"]);
        assert!(g.apply(Event::Last));
        assert_eq!(g.view().cells[at("f4") as usize].piece, Some("chess:bP"));
        assert!(!g.apply(Event::Step(5)), "at the end already");
        assert!(g.apply(Event::First));
        assert_eq!(g.view().step, 0);
        assert!(g.apply(Event::Flip));
        let v = g.view();
        assert_eq!((v.cells[0].piece, v.files[0], v.ranks[0]), (Some("chess:wR"), "h", "1"));
        assert_eq!(g.position(), pgn::START);
    }

    #[test]
    fn a_piece_picked_shows_where_it_goes_and_a_new_move_is_a_variation() {
        let mut g = chess(PGN);
        assert!(!g.apply(Event::Pick(at("e5"))), "an empty square is no pick");
        // White's pawns and knights can move, nothing else.
        let pickable = marked(g.view(), Marks::PICKABLE);
        assert_eq!((pickable.len(), pickable.contains(&at("g1")), pickable.contains(&at("e1"))), (10, true, false));
        assert!(g.apply(Event::Pick(at("e2"))));
        assert_eq!(marked(g.view(), Marks::SELECTED), [at("e2")]);
        assert_eq!(marked(g.view(), Marks::TARGET), [at("e4"), at("e3")]);
        // The game's own move: no new node.
        assert!(g.apply(Event::Pick(at("e4"))));
        assert_eq!((g.view().step, g.work().moves_played, g.label(g.view().line[0])), (1, 6, "e4"));
        assert!(marked(g.view(), Marks::SELECTED).is_empty());
        // A move the game has not: a variation.
        g.apply(Event::Pick(at("b8")));
        g.apply(Event::Pick(at("c6")));
        let v = g.view();
        assert_eq!((v.step, g.work().moves_played, g.label(v.line[1])), (2, 7, "Nc6"));
        g.apply(Event::Step(-1));
        assert_eq!(g.view().branches.iter().map(|&n| g.label(n)).collect::<Vec<_>>(), ["e5", "Nc6"]);
        let text = g.text().unwrap();
        assert!(text.contains("1. e4 e5 {open} (1... Nc6) 2. Nf3"), "{text}");
        let again = chess(&text);
        assert_eq!(again.view().line.len(), 4);
        // The line played alone: 1. e4 Nc6, no other moves.
        let line = g.line_text().unwrap();
        assert!(line.contains("1. e4 *") && !line.contains("Nf3") && line.contains("[White \"Morphy\"]"), "{line}");
        g.apply(Event::Branch(1));
        let line = g.line_text().unwrap();
        assert!(line.contains("1. e4 Nc6 *") && !line.contains("e5"), "{line}");
        // Castling by the king's square.
        let mut c = chess("[FEN \"r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1\"]\n\n*");
        c.apply(Event::Pick(at("e1")));
        assert!(marked(c.view(), Marks::TARGET).contains(&at("g1")));
        c.apply(Event::Pick(at("g1")));
        assert_eq!(c.label(c.view().line[0]), "O-O");
        assert_eq!(c.view().cells[at("f1") as usize].piece, Some("chess:wR"));
    }

    #[test]
    fn a_promotion_asks_which_piece() {
        let mut g = chess("[FEN \"7k/P7/8/8/8/8/8/K7 w - - 0 1\"]\n\n*");
        g.apply(Event::Pick(at("a7")));
        assert!(g.apply(Event::Pick(at("a8"))));
        assert_eq!(g.view().options, ["chess:wQ", "chess:wR", "chess:wB", "chess:wN"]);
        assert!(g.apply(Event::Answer(None)));
        assert!(g.view().options.is_empty());
        assert_eq!((g.view().step, marked(g.view(), Marks::SELECTED), marked(g.view(), Marks::TARGET)), (0, vec![], vec![]));
        // Picked again, it is picked, not let go.
        g.apply(Event::Pick(at("a7")));
        assert_eq!(marked(g.view(), Marks::SELECTED), [at("a7")]);
        g.apply(Event::Pick(at("a8")));
        assert!(g.apply(Event::Answer(Some(3))));
        assert_eq!((g.label(g.view().line[0]), g.view().cells[at("a8") as usize].piece), ("a8=N", Some("chess:wN")));
        // Check, marked on the king.
        let mut g = chess("[FEN \"7k/8/8/8/8/8/8/K5R1 w - - 0 1\"]\n\n*");
        assert!(g.play("g1h1"));
        assert!(!g.play("h1h2"), "Black to move");
        assert_eq!(marked(g.view(), Marks::CHECK), [at("h8")]);
        assert!(g.play("Kg7"));
        assert_eq!(g.position(), "8/6k1/8/8/8/8/8/K6R w - - 2 2");
    }

    #[test]
    fn go_on_points() {
        let mut g = Game::open(Format::Sgf, b"(;SZ[5]PB[Kim]AB[ae][ce];W[be];B[bd]C[taken])");
        let v = g.view();
        assert_eq!((v.on, v.columns, v.rows, v.files[0], v.ranks[0]), (crate::On::Points, 5, 5, "A", "5"));
        g.apply(Event::Last);
        let v = g.view();
        // White's stone at b1 had no liberty left once Black played b2.
        assert_eq!((v.cells[21].piece, v.cells[16].piece, v.comment.as_str()), (None, Some("go:b"), "taken"));
        assert_eq!(marked(v, Marks::LAST), [16]);
        assert!(g.view().tags.contains(&("Black".to_string(), "Kim".to_string())));
        // A point taken is no move; an empty one is White's stone.
        assert!(!g.apply(Event::Pick(16)));
        assert!(!g.view().cells[16].marks.has(Marks::PICKABLE) && g.view().cells[0].marks.has(Marks::PICKABLE));
        assert!(g.apply(Event::Pick(0)));
        let last = *g.view().line.last().unwrap();
        assert_eq!((g.view().cells[0].piece, g.label(last)), (Some("go:w"), "3 ○ A5"));
        assert!(g.play("pass"));
        assert!(g.position().starts_with("SZ[5]AB[") && g.position().ends_with("PL[W]"), "{}", g.position());
        assert!(!g.play("Z9"));
    }

    #[test]
    fn shogi_xiangqi_and_draughts_shown() {
        let mut g = Game::open(Format::Kif, KIF.as_bytes());
        g.apply(Event::Last);
        let v = g.view();
        assert_eq!((v.columns, v.rows, v.files[0], v.ranks[8]), (9, 9, "9", "九"));
        assert_eq!(v.hands, [vec![("shogi:B", 1)], vec![("shogi:b", 1)]]);
        assert_eq!(v.cells[0].piece, Some("shogi:l"));
        assert!(!g.play("7g7f") && g.text().is_none());
        let g = Game::open(Format::Xiangqi, b"[Game \"Chinese Chess\"]\n\n1. C2.5 *\n");
        let v = g.view();
        assert_eq!((v.on, v.cells.len(), v.cells[0].piece, v.cells[89].piece), (crate::On::Points, 90, Some("xiangqi:bR"), Some("xiangqi:rR")));
        let g = Game::open(Format::Pdn, b"[GameType \"20\"]\n\n1. 32-28 *\n");
        let v = g.view();
        assert_eq!((v.columns, v.rows, v.cells.iter().filter(|c| c.piece == Some("draughts:wM")).count()), (10, 10, 20));
    }

    const KIF: &str = "手合割：平手\n先手：A\n後手：B\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２二角成(88)\n   4 同　銀(31)\n";

    /// A shogi square's cell by its file and rank (`7g` is 7, 7).
    fn shogi(file: u32, rank: u32) -> u32 {
        (9 - file) + (rank - 1) * 9
    }

    #[test]
    fn shogi_by_picking_with_the_promotion_question_and_a_drop() {
        let mut g = Game::open(Format::Kif, KIF.as_bytes());
        let played = g.work().moves_played;
        // Sente's pawns, lance, knights, silvers, golds, king and rook can move; the bishop not.
        let pickable = marked(g.view(), Marks::PICKABLE);
        assert!(pickable.contains(&shogi(7, 7)) && !pickable.contains(&shogi(8, 8)) && !pickable.contains(&shogi(3, 3)), "{pickable:?}");
        assert!(g.apply(Event::Pick(shogi(7, 7))));
        assert_eq!((marked(g.view(), Marks::SELECTED), marked(g.view(), Marks::TARGET)), (vec![shogi(7, 7)], vec![shogi(7, 6)]));
        // The game's own moves, picked: no new node.
        g.apply(Event::Pick(shogi(7, 6)));
        assert!(g.play("3c3d"));
        g.apply(Event::Pick(shogi(8, 8)));
        assert!(g.apply(Event::Pick(shogi(2, 2))));
        assert_eq!(g.view().options, ["shogi:+B", "shogi:B"]);
        assert_eq!((g.option_text(0).as_deref(), g.option_text(1).as_deref(), g.option_text(2)), (Some("8h2b+"), Some("8h2b"), None));
        assert!(g.apply(Event::Answer(Some(0))));
        assert!(g.play("3a2b"));
        assert_eq!((g.view().step, g.work().moves_played, g.label(g.view().line[3])), (4, played, "△同\u{3000}銀"));
        // Sente's bishop in hand can be dropped; Gote's is not Gote's to move.
        assert_eq!(g.view().hands, [vec![("shogi:B", 1)], vec![("shogi:b", 1)]]);
        assert_eq!(g.hand_marks(), [&[Marks(Marks::PICKABLE)][..], &[Marks::default()][..]]);
        assert!(!g.apply(Event::Pick(82)));
        assert!(g.apply(Event::Pick(81)));
        assert_eq!(g.hand_marks()[0], [Marks(Marks::PICKABLE | Marks::SELECTED)]);
        assert!(marked(g.view(), Marks::TARGET).contains(&shogi(5, 5)) && !marked(g.view(), Marks::TARGET).contains(&shogi(7, 6)));
        assert!(g.apply(Event::Pick(shogi(5, 5))));
        let v = g.view();
        assert_eq!((g.label(v.line[4]), v.cells[shogi(5, 5) as usize].piece, v.hands[0].len(), g.work().moves_played), ("▲５五角打", Some("shogi:B"), 0, played + 1));
        assert!(g.position().ends_with(" w b"), "{}", g.position());
        // The drop again, by USI: the same node.
        g.apply(Event::Step(-1));
        assert!(g.play("B*5e") && !g.play("B*5e"));
        assert_eq!(g.work().moves_played, played + 1);
    }

    #[test]
    fn xiangqi_by_picking_and_by_iccs() {
        let mut g = Game::open(Format::Xiangqi, b"[Game \"Chinese Chess\"]\n\n1. C2.5 *\n");
        let played = g.work().moves_played;
        // Red's cannon on h2, as cells count from Black's side.
        let (h2, e2, h9, g7) = (7 + 7 * 9, 4 + 7 * 9, 7, 6 + 2 * 9);
        assert!(!marked(g.view(), Marks::PICKABLE).contains(&h9));
        assert!(g.apply(Event::Pick(h2)));
        assert!(marked(g.view(), Marks::TARGET).contains(&e2));
        assert!(g.apply(Event::Pick(e2)));
        assert_eq!((g.view().step, g.work().moves_played), (1, played));
        assert!(!g.play("h2e2") && !g.play("h9h7"), "Black's turn; a horse does not move so");
        assert!(g.play("H9-G7"));
        assert_eq!((g.label(g.view().line[1]), g.view().cells[g7 as usize].piece, g.work().moves_played), ("h9g7", Some("xiangqi:bN"), played + 1));
        assert_eq!(marked(g.view(), Marks::LAST), [h9, g7]);
        let again = Game::open(Format::Xiangqi, g.text().unwrap().as_bytes());
        assert_eq!((again.view().line.len(), again.label(again.view().line[1])), (2, "h9g7"));
    }

    #[test]
    fn draughts_by_picking_and_the_capture_path_question() {
        let mut g = Game::open(Format::Pdn, b"[GameType \"20\"]\n\n1. 32-28 *\n");
        // Square 32's cell on the 10 x 10 board: row 6, column 3.
        let cell = |n: u32| { let (y, k) = ((n - 1) / 5, (n - 1) % 5); 2 * k + (y % 2 == 0) as u32 + y * 10 };
        assert_eq!(marked(g.view(), Marks::PICKABLE), (31..=35).map(cell).collect::<Vec<_>>());
        g.apply(Event::Pick(cell(32)));
        assert_eq!(marked(g.view(), Marks::TARGET), [cell(27), cell(28)]);
        g.apply(Event::Pick(cell(28)));
        assert_eq!((g.view().step, g.work().moves_played), (1, 1));
        assert!(g.play("19-23") && g.play("28x19"));
        assert_eq!(g.label(g.view().line[2]), "28x19");
        assert_eq!(g.view().cells[cell(23) as usize].piece, None);
        // English draughts: White's man on 30 takes two either way round and lands on 14.
        let mut g = Game::open(Format::Pdn, b"[GameType \"21\"]\n[FEN \"W:W30:B17,18,25,26\"]\n\n*");
        let cell = |n: u32| { let (y, k) = ((n - 1) / 4, (n - 1) % 4); 2 * k + (y % 2 == 0) as u32 + y * 8 };
        g.apply(Event::Pick(cell(30)));
        assert_eq!(marked(g.view(), Marks::TARGET), [cell(14)]);
        assert!(g.apply(Event::Pick(cell(14))));
        assert_eq!(g.view().options, ["draughts:wM", "draughts:wM"]);
        let paths = [g.option_text(0).unwrap(), g.option_text(1).unwrap()];
        assert!(paths.contains(&"30x21x14".to_string()) && paths.contains(&"30x23x14".to_string()), "{paths:?}");
        let right = paths.iter().position(|p| p == "30x23x14").unwrap() as u32;
        assert!(g.apply(Event::Answer(Some(right))));
        let v = g.view();
        assert_eq!((g.label(v.line[0]), v.cells[cell(25) as usize].piece, v.cells[cell(26) as usize].piece), ("30x23x14", Some("draughts:bM"), None));
        // By its ends alone a capture is played only when one path fits.
        g.apply(Event::First);
        assert!(!g.play("30x14") && g.play("30x21x14"));
    }

    #[test]
    fn the_tree_and_the_marks_a_comment_draws() {
        let mut g = chess("{[%csl Ye4]} 1. e4! {good [%cal Gg1f3,Rd2d4]} (1. d4?! {also}) e5 $14 *");
        assert_eq!(g.view().marks_drawn, [Arrow { from: at("e4"), to: at("e4"), colour: 'Y' }]);
        g.apply(Event::Step(1));
        assert_eq!(g.view().marks_drawn, [Arrow { from: at("g1"), to: at("f3"), colour: 'G' }, Arrow { from: at("d2"), to: at("d4"), colour: 'R' }]);
        g.apply(Event::Flip);
        assert_eq!(g.view().marks_drawn[0], Arrow { from: 63 - at("g1"), to: 63 - at("f3"), colour: 'G' });
        g.apply(Event::Step(1));
        assert!(g.view().marks_drawn.is_empty());
        let t = g.tree().unwrap();
        let e4 = t.roots[0] as usize;
        assert_eq!((t.nodes[e4].nags.as_slice(), t.nodes[e4].after.as_str()), (&[1u8][..], "good"));
        let d4 = t.roots[1] as usize;
        assert_eq!((t.nodes[d4].san.as_str(), t.nodes[d4].nags.as_slice(), t.nodes[d4].after.as_str()), ("d4", &[6u8][..], "also"));
        assert_eq!(t.nodes[t.nodes[e4].children[0] as usize].nags, [14]);
        assert!(t.layout().iter().any(|k| matches!(k, pgn::Token::Open { depth: 1 })));
        // A move played is in the tree too.
        g.apply(Event::Flip);
        g.apply(Event::Pick(at("g1")));
        g.apply(Event::Pick(at("f3")));
        assert_eq!(g.tree().unwrap().nodes.last().unwrap().san, "Nf3");
        assert!(g.go_tree().is_none());
        let go = Game::open(Format::Sgf, b"(;SZ[9];B[ee]C[centre])");
        assert_eq!((go.tree().is_none(), go.go_tree().unwrap().nodes[1].comment.as_str()), (true, "centre"));
    }

    #[test]
    fn whatever_the_bytes() {
        let mut seed = 9u64;
        for f in [Format::Pgn, Format::Sgf, Format::Kif, Format::Xiangqi, Format::Pdn, Format::Csa] {
            for _ in 0..200 {
                let bytes: Vec<u8> = (0..64).map(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    b"1. e4 (;B[aa]) [] {} 7g7f -=+xXQK0123456789abcdefgh\n"[(seed >> 33) as usize % 51]
                }).collect();
                let mut g = Game::open(f, &bytes);
                for e in [Event::Last, Event::Pick(0), Event::Pick(63), Event::Pick(9999), Event::Answer(Some(7)), Event::Branch(3), Event::Go(99), Event::Flip, Event::Step(-3)] {
                    g.apply(e);
                }
                let _ = (g.position().len(), g.text());
                g.play("e2e4");
            }
        }
    }
}
