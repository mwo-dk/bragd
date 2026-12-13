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
    /// The cell picked (its index unflipped, rows from the top), with the moves from it.
    picked: Option<u32>,
    /// The moves the last pick could mean, waiting on the answer to the view's question.
    pending: Vec<Move>,
    /// The legal moves from the cell picked (chess).
    from_picked: Vec<Move>,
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
        let mut game = Game { record, family, at: None, picked: None, pending: vec![], from_picked: vec![], view: View::default(), work: Work::default() };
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
                    Some(mv) => self.play_chess(mv),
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

    /// Plays a move given in notation, as an engine gives it: UCI or SAN (chess), a point or
    /// `pass` (Go, `Q16`). False when it is no legal move here, or the family is not played
    /// here yet (shogi, xiangqi, draughts are shown and stepped through only).
    pub fn play(&mut self, mv: &str) -> bool {
        let done = match self.family {
            Family::Chess => {
                let Some(b) = self.board() else { return false };
                let found = b.legal_moves().as_slice().iter().copied().find(|m| {
                    m.to_uci(CastlingNotation::KingDestination) == mv || m.to_uci(CastlingNotation::KingTakesRook) == mv
                });
                match found.or_else(|| pgn::san_move(&b, mv)) {
                    Some(m) => {
                        self.play_chess(m);
                        true
                    }
                    None => false,
                }
            }
            Family::Go => self.play_go(go_point(mv, self.go_size())),
            _ => false,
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
        Some(write_pgn(g))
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
        Some(write_pgn(&line))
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

    fn play_chess(&mut self, mv: Move) {
        let Some(b) = self.board() else { return };
        let san = pgn::san(&b, mv);
        let after = b.make_move(mv);
        let (white, number) = (b.side_to_move() == rules_chess::Color::White, b.fullmove_number());
        let depth = self.depth(self.at, self.children(self.at).len() as u32);
        let (from, to) = (mv.from().index(), shown_to(mv));
        self.add_child(
            |r, c| matches!(r, Record::Tree(g) if g.nodes[c as usize].san == san),
            |r, at, _| {
                let Record::Tree(g) = r else { unreachable!("a chess game is a tree") };
                let n = g.nodes.len() as u32;
                g.nodes.push(pgn::Node { san: san.clone(), parent: at, fen: Some(pgn::fen(&after)), from: Some(from), to: Some(to), white, number, depth, ..Default::default() });
                match at {
                    Some(p) => g.nodes[p as usize].children.push(n),
                    None => g.roots.push(n),
                }
                n
            },
        );
    }

    fn pick(&mut self, cell: u32) {
        match self.family {
            Family::Chess => self.pick_chess(cell),
            Family::Go => {
                let w = self.go_size().0 as u32;
                if w > 0 {
                    self.play_go(Some(Some(((cell % w) as u8, (cell / w) as u8))));
                }
            }
            _ => {}
        }
    }

    fn pick_chess(&mut self, cell: u32) {
        let Some(b) = self.board() else { return };
        if cell >= 64 {
            return;
        }
        let sq = rules_chess::Square::new(((7 - cell / 8) * 8 + cell % 8) as u8);
        let legal = b.legal_moves();
        if self.picked.is_some() {
            let moves: Vec<Move> = self.from_picked.iter().copied().filter(|m| m.to() == sq || shown_to(*m) == sq.index()).collect();
            if moves.len() == 1 {
                self.play_chess(moves[0]);
                return;
            }
            if !moves.is_empty() {
                // A promotion: which piece, the queen first. The pick stays until it is answered.
                self.pending = moves;
                self.pending.sort_by_key(|m| std::cmp::Reverse(m.promotion_role()));
                return;
            }
        }
        self.from_picked.clear();
        self.from_picked.extend(legal.as_slice().iter().copied().filter(|m| m.from() == sq));
        self.picked = (!self.from_picked.is_empty() && self.picked != Some(cell)).then_some(cell);
        if self.picked.is_none() {
            self.from_picked.clear();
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
        for m in &self.pending {
            if let Some(r) = m.promotion_role() {
                let white = self.board().is_none_or(|b| b.side_to_move() == rules_chess::Color::White);
                let letter = r.letter().unwrap_or('Q');
                v.options.push(pieces::chess(if white { letter } else { letter.to_ascii_lowercase() }));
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
                if let Some(b) = pgn::board(fen) {
                    for m in b.legal_moves().as_slice() {
                        mark(v, cell(m.from().index()), Marks::PICKABLE);
                    }
                }
                if let Some(p) = self.picked {
                    mark(v, p as usize, Marks::SELECTED);
                    for m in &self.from_picked {
                        mark(v, cell(shown_to(*m)), Marks::TARGET);
                    }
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
fn shown_to(m: Move) -> u8 {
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
fn write_pgn(g: &pgn::Game) -> String {
    let mut out = String::new();
    for (k, v) in &g.tags {
        out.push_str(&format!("[{k} \"{}\"]\n", v.replace('\\', "\\\\").replace('"', "\\\"")));
    }
    out.push('\n');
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
                words.push(w);
            }
            pgn::Token::Comment { text } => words.push(format!("{{{}}}", text.replace('}', ")"))),
            pgn::Token::Open { .. } => words.push("(".into()),
            pgn::Token::Close { .. } => words.push(")".into()),
            pgn::Token::Result { text } => words.push(text),
        }
    }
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
        let kif = "手合割：平手\n先手：A\n後手：B\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２二角成(88)\n   4 同　銀(31)\n";
        let mut g = Game::open(Format::Kif, kif.as_bytes());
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
