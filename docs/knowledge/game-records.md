[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# Game records

Senet, Ur, backgammon and tafl Games come in files of their own, not PGN. Each opens in place on its Family's **Databases** page, as any [Foreign database](foreign-databases.md) does, and imports into a Library. Each Game is played again by the Family's own rules, so replay steps through it on its board. In F1 these are the `senet_files`, `ur_files`, `backgammon_files` and `tafl_files` entries.

| Family | Files | Whose format | Rules |
|---|---|---|---|
| Senet | `.senet` | Bragd's own | Kendall's |
| Ur | `.ur` | Bragd's own | Finkel's, Masters', Blitz and Aseb, from the `Variant` tag (Finkel's without one) |
| Backgammon | `.mat`, `.sgf` | GNU Backgammon's match text and its SGF (`GM[6]`); Jellyfish and other programs write `.mat` too | Backgammon with the doubling cube, and beavers and raccoons in money play; nackgammon and hypergammon (1 to 3 checkers a side) from their own arrays |
| Tafl | `.otg` | OpenTafl's game records | Copenhagen and Fetlar hnefatafl, brandubh and tablut, from the rules tag, with the record's own choices of escape, king, throne, shieldwall and exit fort, and of who moves first |

Bragd's own formats are described in the [bragd-gamefiles README](../../crates/bragd-gamefiles/README.md). A Senet or Ur turn is a throw and the move played with it.

![A Senet Game from a .senet file in replay: the thirty houses in three rows, the cones and spools after 20 turns, and the move list with each throw numbered and the move made with it](../screenshots/records-senet-1100.png)
*Senet → Databases, with a `.senet` file open and its Game in replay.*

![An Ur Game under Masters' rules from a .ur file in replay, in a narrow window: the board with its rosettes above the move list](../screenshots/records-ur-390.png)
*An Ur Game in replay at 390 px wide.*

![The first game of a three-point backgammon match from a .mat file in replay: the board after a double was taken, with the cube on 2, and the move list with each roll, turn and cube action](../screenshots/records-backgammon-1100.png)
*Backgammon → Databases, with a `.mat` file open and its first game in replay.*

![A brandubh game from an OpenTafl record in replay, in a narrow window: the seven by seven board after a capture](../screenshots/records-tafl-390.png)
*A tafl record in replay at 390 px wide.*

## How to reach it

1. In the sidebar, open **Senet**, **Ur**, **Backgammon** or **Tafl** and choose **Databases**.
2. On the *Files* tab, press **Open a file…** and choose the file.
3. Click a Game in the list to replay it. **←** and **→** step through it, **Home** and **End** go to the start and the end.
4. **Import into Library** puts the file's Games into the default Library, where they replay the same way.

A backgammon match file lists each game of the match on a row of its own, with the match length in the *Match to* column. A tafl record's row names its ruleset in the *Variant* column.

## What it needs

Only the file.

## Settings and config.toml

None of its own. The Family must be on in *Settings → Game families* for its **Databases** page to show; a file of a Family that is off still opens, with a notice.

## Questions

#### What happens to a Game with a turn that cannot be played?

Replay stops after the last turn that could be played and says which move could not be. An import keeps the Game up to that turn.

#### Why does Ur's list say Light and Dark, Senet's Evens and Odds, and tafl's Attackers and Defenders?

Those are the Sides' names in Bragd's Ur, Senet and tafl. The file's first Side is Light in Ur and Evens in Senet. In an OpenTafl record the `attackers` and `defenders` tags name the players.

#### How does Bragd tell a backgammon SGF file from a go one?

By its first bytes: a backgammon SGF file says `GM[6]`, a go one `GM[1]`. A `.sgf` file of backgammon games opens on Backgammon's page, and its import goes into Backgammon.

#### Where is the match score?

At the start of each game's replay, above the move list: the score before the game, the match length, and whether it is the Crawford game, in which no one may double. Money games show none.

#### Which backgammon games does Bragd not play?

Variants other than nackgammon and hypergammon, such as acey-deucey. A file that names one says so, and its games show no moves. Nackgammon and hypergammon play by backgammon's rules from their own starting arrays, and a game set up part way through replays from its position.

#### What are beavers and raccoons?

A money-play option. A player who is doubled may take and at once double again, keeping the cube: a beaver. The first player must take it, or may answer the same way: a raccoon. The move list shows each as a *take* and a *double* by the same player. A match does not allow them, so a beaver in a match game stops its replay there.

![A money game of hypergammon from an SGF file in replay, in a narrow window: three checkers a side, the cube on 4 on Black's side after a beaver, and the move list with double, take, double, take](../screenshots/records-hypergammon-390.png)
*A hypergammon money game after Black's beaver, at 390 px wide.*

#### Which tafl records does Bragd not play?

Bragd plays a record under the ruleset of its board's size that is nearest to its rules tag, with the tag's own choices in place: the escape (corners or edges), how the king is captured (also a king strong only on and beside the throne, `ks:c`), whether he takes part in captures (also only as the far side of one, `ka:a`, or only as the piece that moves, `ka:h`), what the throne is hostile to (also to the defenders with the king on it) and who may pass it, which squares are the corners and the throne and whom they are hostile to (or none at all, as in Sea Battle), whether the king may return to the throne, fortresses, speed limits, Linnaean capture, the shieldwall, the exit fort, encirclement, and who moves first. OpenTafl's own brandubh, with its weak king, is one of these. The *Rules* header shows the record's rules tag.

The board marks the throne, the corners and any fortresses alike. In Foteviken tablut the fortresses are the four squares in the middle of each edge, and only a piece already in one may step into one:

![A Foteviken tablut record in replay, in a narrow window: the nine by nine board with no corner squares and the four fortresses of four squares marked in the middle of each edge](../screenshots/records-tafl-fortress-390.png)
*A Foteviken tablut record with its fortresses, at 390 px wide.*

What no ruleset of Bragd's can be made to play stops the record, and its replay names what it asks for. An import keeps its players and result without moves.

| What the rules tag asks for | Issue |
|---|---|
| Berserk moves, knights, commanders, mercenaries and guards | [#640](https://github.com/mwo-dk/bragd/issues/640) |
| A board other than 7, 9 or 11 squares | [#641](https://github.com/mwo-dk/bragd/issues/641) |
| OpenTafl's threefold rule (`tfr`), which is not read: repetition follows Bragd's ruleset | [#642](https://github.com/mwo-dk/bragd/issues/642) |

#### Can I save a Game I played as a `.senet` or `.ur` file?

Yes. On Play, a Senet or Ur Game has **Save as…** (**Ctrl+S**, **⌘S** on macOS) in the bar. It writes the Game so far, every throw and move, as a `.senet` or `.ur` file where you pick. The file names the date, and the Engine or Bot by its name on the side it played; a Ur file also names its rule set in its `Variant` tag. A Game not finished is saved with the result `*`, and a last throw whose move is not yet made is kept. Opening the file under Databases replays the same Game.

---
[← Previous: Foreign databases](foreign-databases.md) · [Next: Libraries →](libraries.md)
