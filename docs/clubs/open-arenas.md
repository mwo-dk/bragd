[← README](../../README.md) · [Docs index](../README.md) · [Clubs](README.md)

# Open arenas

An open arena is a [Club arena](arenas.md) that belongs to no Club. Anyone signed in on the Bragd server can join it, within its rating limits. Only a moderator of the server makes one, and a moderator can remove a player and void their results. In F1 → Features this is the entry `open_arenas`.

![Play with Friends, 1100 px wide: the open arena Weekend arena with its rating limits, the moderator's panel with one report, the Games on and the standings](../screenshots/open-arenas-1100.png)
*An open arena as a moderator sees it, at 1100 px.*

![The same at 390 px: the report, the moderator's panel and the Games on below each other](../screenshots/open-arenas-390.png)
*At 390 px.*

## Contents

- [How to reach it](#how-to-reach-it)
- [Joining](#joining)
- [Reporting a player](#reporting-a-player)
- [Moderators](#moderators)
- [Making an open arena](#making-an-open-arena)
- [Questions](#questions)

## How to reach it

| Where | What |
|---|---|
| **Play with Friends** → **Online Tournaments** | Every open arena, marked *Open arena* in place of a Club. Open one to read its rules, join, play or watch |
| The open arena → **Report a player** | Tells the moderators about a player in the arena |
| The open arena → **Moderator** | For moderators only: the reports from this arena, and **Remove a player…** |
| **Clubs** → an arena → **Run online…** → **Server Club** → **Open arena: anyone signed in** | For moderators only: hands the arena to the server as an open arena |

As for every online Tournament, the section shows once a Bragd server address is set and you are signed in.

## Joining

An open arena plays as a [Club arena](arenas.md#playing) does: you are paired whenever you are free and on its page, and wins in a row count double. Its rules, which you read and accept before joining, also say who may join:

| Limit | What it means |
|---|---|
| Server rating from … to … | Your server rating in the arena's Game family must be within it, when you join |
| At least … rated Games | You must have played that many rated Games on the server in that Game family |

A player with no rated Game yet counts as 1500, with no Games. When you fall outside a limit, the server says which one and you do not join. A limit is checked only when you join: a rating that changes during the arena does not remove you.

In the standings, each player's rating is their server rating when they joined.

## Reporting a player

**Report a player** asks whom and what happened. The report goes to the same place as a report from [Play with Friends](../online/play-with-friends.md), for the server's operator, and it also names the arena, so the arena's moderators see it. The player is not told. A player may make 20 reports a day, all reports together.

## Moderators

A moderator is an account the operator of the Bragd server names. Nobody can make themselves one, and Bragd has no button for it: the operator adds the account on the server ([packaging/server/README.md](../../packaging/server/README.md#moderators)).

In an open arena a moderator has the **Moderator** panel, and the director's controls:

| Control | What it does |
|---|---|
| The reports | Each report from this arena: the player and what happened, newest first, with **Remove** beside a player still playing |
| **Remove a player…** | Choose the player and say why. They are out of the arena, and their results are void |
| **Start now**, **Result…**, the public watch link | As a [director's](arenas.md#making-an-arena) |

Removing a player and voiding their results:

- their Game under way ends, and their opponent wins it by forfeit;
- each Game they played in the arena counts as a win by forfeit for their opponent, worth 2 points and never doubled;
- they are left with 0 points, and cannot join the arena again;
- the Tournament's log keeps who removed them and why.

Their server ratings from Games already played stay as they are.

## Making an open arena

A moderator makes the arena on the Clubs page as any [Club arena](arenas.md#making-an-arena), then in **Run online…** chooses **Open arena: anyone signed in** as the server Club. The form then also has:

| Field | What it sets |
|---|---|
| **Lowest server rating** | Players rated below it do not join. Empty: no lowest |
| **Highest server rating** | Players rated above it do not join. Empty: no highest |
| **Rated Games at least** | How many rated Games on the server a player needs in the arena's Game family. 0: none |

An open arena has no Club members to link, so it needs no invite code. Its results come home into the moderator's Club file as any arena's do, every player as a guest.

## Questions

#### Why can I not join an open arena?

Its rules say who may join. Your server rating in its Game family is outside its limits, or you have played fewer rated Games there than it asks. Play rated Games on Play online and try again.

#### Who are the moderators?

Accounts the operator of the Bragd server named. Bragd does not list them, and no player can name one.

#### Does a removed player's opponent lose anything?

No. Every Game against the removed player counts as a win by forfeit for the opponent, whatever the Game's result was.

#### Are ratings changed back when a player is removed?

No. Removing a player voids their arena results, not the server ratings of the Games already played.

#### Can a Club arena have rating limits?

Not from the app. A Club arena is for the Club's members and its guests, and the director decides who comes.

---
[← Previous: Club arenas](arenas.md) · [Next: Reporting results to your federation →](reporting-results.md)
