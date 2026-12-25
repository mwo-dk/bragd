[← README](../../README.md) · [Docs index](../README.md) · [Getting started](README.md)

# Keyboard

Every board can be played from the keyboard, and Play's buttons have keys of their own. Each key is shown on its button, and F1 → Features → *Keyboard* lists them.

![Play in chess at 1100 px: the pawn on e2 picked with Enter, the keyboard's dark and light ring on e4, and Ctrl+N, Ctrl+Z and F on New game, Undo and Flip board](../screenshots/keyboard-1100.png)
*The ring on e4 after the arrows and Enter picked the pawn on e2, at 1100 px.*

![The same at 390 px, the keys on the buttons above the board](../screenshots/keyboard-390.png)
*At 390 px the keys stay on their buttons.*

## How to reach it

| Where | What |
|---|---|
| Any board on Play, Analyse or Play online | **Tab** until the ring shows on a square, then the keys below |
| Play and Analyse | The keys on the buttons above and beside the board |
| A table too wide for the window (Disk watch, Clubs, Leagues, Tournaments, Rules), or the move list beside a board | **Tab** to it, then the arrow keys scroll it; a screen reader names it by the heading above it |

## Keys on a board

The board is one stop for **Tab**. The ring starts on the piece you selected, or where it was last.

| Key | What it does |
|---|---|
| **←** **→** **↑** **↓** | Moves the ring to the next square that way on the screen. Draughts skips the light squares; backgammon goes from point to point, and on to the bar and the tray |
| **Home**, **End** | The first or the last square |
| **Enter** or **Space** | Picks the square, as a click does: the piece first, then the square it goes to |

Which squares a piece can go to is Bragd's rules, as with the mouse: a key never makes a move a click could not.

## Keys on Play

| Key | Button | When |
|---|---|---|
| **Ctrl+N** (**⌘N** on macOS) | New game | Always |
| **Ctrl+Z** (**⌘Z** on macOS) | Undo | When there is a move to take back |
| **Ctrl+S** (**⌘S** on macOS) | Save as… | Ur and senet, once a throw is made |
| **F** | Flip board | Always |
| **T** | Throw | Backgammon, Ur and senet, when it is your throw |
| **P** | Pass | When passing is legal, as in go |

## Keys on an online Tournament

| Key | Button | When |
|---|---|---|
| **B** | Side boards | On an online Tournament's page, when its Round has boards ([Online Tournaments](../clubs/online-tournaments.md#side-boards)) |

A key does nothing while you type in a field, while a list is open, or while the wizard or a dialog is open.

Click one of these buttons three times without ever pressing its key, and a [hint](help.md) names the key once.

## Questions

#### Why does T do nothing?

Throw is there only when the Side to move throws. In a Game against an Engine, the Engine throws for itself.

#### Why did Bragd name a key?

You clicked a button on Play (New game, Undo, Flip board, Throw or Pass) three times and never pressed its key, so a hint says which key it has. It comes up to three times for each button, only while the notice area is free, and never again once you have pressed that button's key. The counts are kept in `state.json` on your machine.

#### Can I change the keys?

No. They are the same in every language, and shown on their buttons.

#### Why does the arrow key not step through the moves?

On Play the arrows move the ring on the board. Replaying a Game from a Library, ← and → step through its moves.

---
[← Previous: Going back](navigation.md) · [Next: Help (F1) and notices →](help.md)
