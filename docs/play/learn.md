[← README](../../README.md) · [Docs index](../README.md) · [Play](README.md)

# Learn to play

A tutorial for each Game family, in short steps. Each step sets up a board and names one thing to do on it: move the knight to f3, capture the stone. You make the move on the board. Bragd checks every try with the Family's own rules, the same ones Play uses, and says how it went.

<picture><img src="../screenshots/learn-chess-1100.png" alt="Learn to play for chess, 1100 px wide: the knight's step, with the board on the left and, beside it, the goal, the refusal of a knight moved straight ahead with the knight's rule under it, Try again, and the list of steps"></picture>

*Chess, the knight's step: the knight was moved straight ahead, which the rules do not allow, so the knight's rule is shown.*

## How to reach it

Sidebar → a Family → **Rules** → **Learn to play**, at the top of the page. **Rules** stays marked in the sidebar while the tutorial is open. **← Back** returns to the Rules page.

Only the steps of the Variants that are on show ([Game families and Variants](../getting-started/game-families.md)).

## What it needs

Nothing. The tutorial uses no Engine and nothing is downloaded.

## How a step works

| What happens | What Bragd says |
|---|---|
| The move reaches the goal | **Right.**, the rule the step teaches, and **Next step**. The board shows the move made |
| The move is legal, but not the goal | That the move is legal, and the goal again |
| The rules do not allow the move | **The rules do not allow that.**, and the rule that forbids it |
| Several moves fit what you did (a promotion) | *Which move?*, with each move by its notation |

**Try again** sets the step's board up again. The list of steps under the goal opens any step, in any order. A step you have reached once is ticked.

Moving works as in Play: click a piece, then a cell. In Go, click a point. A piece of either Side can be picked: moving the wrong Side's piece is a try like any other, and the rules refuse it.

## The steps

| Family | Steps |
|---|---|
| Chess | The rook, the bishop, the queen, the knight, the king, the pawn, a pawn taking, en passant, promotion, castling, getting out of check, checkmate |
| Go | Placing a stone, capturing a stone, capturing on the edge |

## Settings and config.toml

None. The tutorial follows the Variants that are on.

## Questions

#### Is my progress sent anywhere?

No. Each step you reach is counted in `state.json` on this machine, as a usage signal, and nothing else is kept. The count is what ticks a step in the list.

#### Why can I move the other Side's pieces?

So that the rules can say why not. Every try goes to the rules, and the step's rule is shown when they refuse it.

#### Why does a legal move not count?

A step asks for one thing. A legal move that does something else is legal, so Bragd says so, and names the goal again.

---
[← Previous: Senet](senet.md) · [Next: Knowledge →](../knowledge/README.md)
