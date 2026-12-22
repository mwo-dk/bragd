[← README](../../README.md) · [Docs index](../README.md) · [Play](README.md)

# Learn to play

A tutorial for each Game family, in short steps, then puzzles. Each step sets up a board and names one thing to do on it: move the knight to f3, capture the stone. You make the move on the board. Bragd checks every try with the Family's own rules, the same ones Play uses, and says how it went.

<picture><img src="../screenshots/learn-chess-1100.png" alt="Learn to play for chess, 1100 px wide: the knight's step, with the board on the left and, beside it, the goal, the refusal of a knight moved straight ahead with the knight's rule under it, Try again, and the list of steps"></picture>

*Chess, the knight's step: the knight was moved straight ahead, which the rules do not allow, so the knight's rule is shown.*

## How to reach it

Sidebar → a Family → **Rules** → **Learn to play**, at the top of the page. **Rules** stays marked in the sidebar while the tutorial is open. **← Back** returns to the Rules page.

It is offered in two more places:

| Where | What |
|---|---|
| **Play**, in a Family you have not played yet | *New to Chess? …* and **Learn to play**, above the board. The line goes once you have moved in a Game of that Family or reached one of its steps |
| The install wizard, *Your games* step | *Learn Chess* and the like, one button per Family that is on. The one you pick opens when the wizard is done or closed ([The install wizard](../getting-started/first-start.md)) |

It is in F1 → Features as *Learn to play* (`learn`), and its Tip suggests it to someone who has not reached a step yet.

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

Moving works as in Play: click a piece, then a cell. In Go, click a point. In shogi, pick a piece in hand in the tray, then a square; in Seirawan chess, pick the hawk or elephant in the tray, then the piece that leaves its square and where it goes. A button under the goal plays a move that has no square, such as janggi's **Pass**. A piece of either Side can be picked: moving the wrong Side's piece is a try like any other, and the rules refuse it.

## The steps

| Family | Variant | Steps |
|---|---|---|
| Chess | Chess | The rook, the bishop, the queen, the knight, the king, the pawn, a pawn taking, en passant, promotion, castling, getting out of check, checkmate |
| | Chess960 | Castling onto the rook |
| | Shatranj | The alfil, the ferz |
| | Chaturanga | The elephant |
| | King of the Hill | Winning on the hill |
| | Racing Kings | The race to the eighth rank, with no check allowed |
| | Seirawan chess | Gating the hawk |
| | Capablanca chess | The archbishop, the chancellor |
| Xiangqi | Xiangqi | The chariot, the horse, the elephant, the advisor, the general, the cannon, the soldier |
| | Janggi | The cannon, the elephant, the palace diagonals, passing |
| Shogi | Shogi | The pawn, the silver, the gold, the knight, promotion, drops |
| Go | Go 9×9 | Placing a stone, capturing a stone, capturing on the edge |
| Draughts | English checkers | A man's move, a compulsory capture |
| | International draughts | Taking the most, crowning a man |
| | Brazilian draughts | The flying king |
| Tafl | Hnefatafl (Copenhagen) | Moving, capturing, the king's escape to a corner |
| Backgammon | Backgammon | Moving by the dice, hitting a blot, coming in from the bar, bearing off |
| Ur | The Royal Game of Ur | Entering, the rosette, capturing, bearing off |
| | Ur (Masters) | The rosette that is not safe |
| | Ur (Blitz) | Round the far end |
| | Aseb | Bearing off at the end of the long row |
| Senet | Senet | Moving by the sticks, swapping, the House of Beauty, bearing off |

The other tafl Variants, Go 13×13 and 19×19 play by the same rules as the steps above, so they have no steps of their own. A Variant that is off takes its steps with it.

### Backgammon, Ur and senet

The dice are thrown for you: each step starts with the throw it is about. In backgammon you move one checker at a time, as in Play; the turn is judged once both dice are used, and **Try again** takes the checkers back. Bring a piece in from the tray of waiting pieces in Ur, and click the tray of pieces off the board to bear off where the rules allow it.

## Puzzles

After the steps come puzzles: the teaching positions from **Rules** whose move is the one to find, such as the back-rank mate or the ladder in Go. Each names the position's title; find the move. A legal move that is not the one says so, without giving the answer away. Once you find it, the position's whole explanation is shown. The same positions, with their moves named, are on the Rules page, under *Teaching positions*.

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
