[← README](../../README.md) · [Docs index](../README.md) · [Clubs](README.md)

# Club arenas

An arena is an [online Tournament](online-tournaments.md) with no Rounds. It runs on the Bragd server for a fixed time. Whoever is free is paired at once with someone else who is free, so nobody waits for a Round to end. A director of the Club makes it for the Club's members and invited guests. In F1 → Features this is the entry `arenas`.

![Play with Friends, 1100 px wide: the arena Julearena with 24 minutes left, the director's controls, two Games on, and the standings with Anna Holm on a streak](../screenshots/arenas-1100.png)
*An arena as its director sees it, at 1100 px.*

![The same at 390 px: the Games on and the standings below the director's controls](../screenshots/arenas-390.png)
*At 390 px.*

## Contents

- [How to reach it](#how-to-reach-it)
- [Making an arena](#making-an-arena)
- [Playing](#playing)
- [Scoring](#scoring)
- [Berserk](#berserk)
- [The end](#the-end)
- [Watching, results and ratings](#watching-results-and-ratings)
- [Questions](#questions)

## How to reach it

| Where | What |
|---|---|
| **Clubs** → **New Tournament** → **System** → **Arena** | The director makes the arena in the Club file |
| **Clubs** → the arena → **Run online…** | The director sets its start and length and hands it to the Bragd server |
| **Play with Friends** → **Online Tournaments** | The arenas of your Clubs, marked *Arena*. Open one to join, play, watch or direct it |

As for every online Tournament, the section shows once a Bragd server address is set and you are signed in.

## Making an arena

1. On the Clubs page, make a new Tournament and pick **Arena** as its system. It has no Rounds to set. Do not register players: they join themselves.
2. Click **Run online…** and fill in the form. It has the fields of [any online Tournament](online-tournaments.md#running-a-tournament-online), and two more:

| Field | What it sets |
|---|---|
| **Starts** | The day and time the arena starts, by your clock. The next full hour unless you change it |
| **Length in minutes** | How long it runs: from 30 to 180 minutes |

**Director in the loop** is not offered: an arena never waits for its director. A short time control suits an arena best, such as 3 minutes and 2 seconds a move.

3. Link the Club's members to their accounts and give guests the invite code, as for any online Tournament.

The arena starts by itself at its time. **Start now** under **Director** starts it at once, and its length counts from then.

## Playing

| What you do | What happens |
|---|---|
| Join, before or during the arena | You accept the rules, as for any online Tournament. You can join while it runs |
| Keep the arena's page open | You are in the queue: *Waiting for an opponent*. The server pairs the queue every few seconds |
| Get paired | Your Game starts at once on Play online, with the arena's time control |
| Finish a Game | Come back to the arena's page, and you are in the queue again |
| Take a break | Leave the arena's page after a Game. Nobody is paired with you until you are back on it |
| **Withdraw** | You leave the arena. Your Games so far count. A Game under way is resigned |

The server pairs the queue by score, highest first, then by rating. Each player meets the nearest one below who is free. Two players never meet twice in a row, and two players who block each other never meet. White goes to the player who has had White less often. With an odd number in the queue, one player waits for the next one who is free.

A player who is paired but does not come within the waiting time loses that Game by forfeit and leaves the queue until they say they are there again. A player who loses the connection loses on time.

## Scoring

| Result | Points |
|---|---|
| A win | 2, or 4 on a streak |
| A draw | 1 |
| A loss | 0 |
| A win by forfeit | 2, never doubled |
| A win after going [berserk](#berserk) | 3, or 5 on a streak |

After two wins in a row a player is on a streak, shown as *on a streak* in the standings. Each further win counts double, until a Game is not won. A draw or a loss ends the streak. A win by forfeit neither starts nor ends one.
The standings rank by points. Players level on points share a place.

## Berserk

Before your first move in an arena's Game, you may go berserk: press **Berserk** beside the board, or **H**. Your own clock is halved at once, and you play the rest of the Game without the increment. Your opponent's clock does not change, unless they go berserk too. *Berserk* shows beside the name of each player who did. In F1 → Features this is the entry `berserk`.

![Play with Friends, 1100 px wide: an arena Game against Anna before your first move, with Berserk and its key H beside Offer a draw and Resign](../screenshots/berserk-1100.png)

![The same at 390 px: Berserk H below the board](../screenshots/berserk-390.png)

| | |
|---|---|
| When | In an arena's Game with a clock, before your first move. Once you have moved, the button is gone and the server refuses it |
| Your clock | Half of the time control, at once. Time you already used before pressing it still counts |
| The increment | None for you for the rest of the Game |
| A win | One point more: 3, or 5 on a streak |
| A draw or a loss | As without berserk |
| A win by forfeit | 2, as without berserk |

The extra point follows the common arena convention, as on Lichess: it is added after a streak doubles the win, and it is never doubled itself. A berserk win counts as a win for the streak, like any other. The server's referee enforces all of it: it halves the clock and drops the increment itself, only in an arena's Game, and only before that player's first move.

## The end

When the time is up, nobody is paired again. Games under way are played out. Once the last one ends, the arena is over.

## Watching, results and ratings

Arenas watch, chat and come home as [online Tournaments](online-tournaments.md#watching) do:

- Members of the Club and the players not playing watch every Game on, in the arena's page and in the [Side boards](online-tournaments.md#side-boards) window. The spectators' Chat is theirs: a player whose Game is on sees none of it, and the two players of a Game have no Chat.
- The director can make a public watch link, and can decide a Game with **Result…**.
- A rated arena changes the players' server ratings, Game by Game.
- On the Clubs page, the arena's results come home into the Club file. Each Game between members rates them in the Club at once. In the Club file each Game is a Round of its own, in the order paired.

## Questions

#### Why was I not paired with the only other player waiting?

You just played them. Two players never meet twice in a row, so you wait until someone else is free.

#### Why did my win count 4?

You had won your last two Games: you were on a streak. Each win counts double until a Game is not won.

#### Why did my win count 5?

You went berserk and were on a streak: the win counts double, 4, and berserk adds 1.

#### Why is the Berserk button gone?

You have moved already, or went berserk once, or the Game has no clock. Berserk is only for the start of an arena's Game.

#### Can I join late?

Yes. Join while the arena runs, and you are paired as soon as someone is free. You start with no points.

#### Why can the director not pause an arena?

An arena runs for a fixed time, and its Games are on while it does. A director can still decide a Game with **Result…**.

#### Can an arena be open to everyone on the server?

Yes, when a moderator of the server makes it: see [Open arenas](open-arenas.md). An arena a Club director makes is for the Club's members and its invited guests.

#### Can I play an arena over the board?

No. An arena needs the server to pair players as they come free. In the Club file the Round tab says so, and **Run online…** is the way to play it.

---
[← Previous: Online Tournaments](online-tournaments.md) · [Next: Open arenas →](open-arenas.md)
