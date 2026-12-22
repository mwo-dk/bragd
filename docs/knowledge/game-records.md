[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# Senet and Ur files

Senet and Ur Games are kept in Bragd's own text formats, `.senet` and `.ur`. Each turn is a throw and the move played with it. The formats are described in the [bragd-gamefiles README](../../crates/bragd-gamefiles/README.md). Such a file opens in place on the Family's **Databases** page, as any [Foreign database](foreign-databases.md) does, and imports into a Library. Each Game is played again by the Family's own rules, so replay steps through it on its board, throw by throw. In F1 these are the `senet_files` and `ur_files` entries.

![A Senet Game from a .senet file in replay: the thirty houses in three rows, the cones and spools after 20 turns, and the move list with each throw numbered and the move made with it](../screenshots/records-senet-1100.png)
*Senet → Databases, with a `.senet` file open and its Game in replay.*

![An Ur Game under Masters' rules from a .ur file in replay, in a narrow window: the board with its rosettes above the move list](../screenshots/records-ur-390.png)
*An Ur Game in replay at 390 px wide.*

## How to reach it

1. In the sidebar, open **Senet** or **Ur** and choose **Databases**.
2. On the *Files* tab, press **Open a file…** and choose a `.senet` or `.ur` file.
3. Click a Game in the list to replay it. **←** and **→** step through its throws and moves, **Home** and **End** go to the start and the end.
4. **Import into Library** puts the file's Games into the default Library, where they replay the same way.

## What it needs

Only the file.

| Family | Files | Variants |
|---|---|---|
| Senet | `.senet` | Kendall's rules |
| Ur | `.ur` | Finkel's, Masters', Blitz and Aseb, from the `Variant` tag (Finkel's without one) |

## Settings and config.toml

None of its own. The Family must be on in *Settings → Game families* for its **Databases** page to show; a file of a Family that is off still opens, with a notice.

## Questions

#### What happens to a Game with a turn that cannot be played?

Replay stops after the last turn that could be played and says which move could not be. An import keeps the Game up to that turn.

#### Why does Ur's list say Light and Dark, and Senet's Evens and Odds?

Those are the Sides' names in Bragd's Ur and Senet. The file's `White` is the first Side: Light in Ur, Evens in Senet.

#### Can I save a Game I played as a `.senet` or `.ur` file?

Not yet ([#632](https://github.com/mwo-dk/bragd/issues/632)). Bragd reads these files, and an import keeps their Games in a Library.

---
[← Previous: Foreign databases](foreign-databases.md) · [Next: Libraries →](libraries.md)
