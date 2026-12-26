[← README](../../README.md) · [Docs index](../README.md) · [Clubs](README.md)

# Online Tournaments

A Club can run a Tournament on the Bragd server. The director sets it up in the Club file as usual and hands it to the server. The server then pairs each Round with the same pairing systems as [over the board](tournaments.md), starts the Games with its own clocks, and records the results. The players play their Games on [Play with Friends](../online/play-with-friends.md). Members of the Club watch every board live. The results and the Club ratings come back into the Club file. In F1 → Features this is the entry `online_tournaments`, and the window of other boards is `side_boards`.

![Play with Friends, 1100 px wide: the Online Tournament Julehygge in Round 2, the director's controls with a forfeit waiting, three boards, the standings and the spectators' Chat](../screenshots/online-tournaments-1100.png)
*An online Tournament as its director sees it, at 1100 px.*

![The same at 390 px: the boards and the standings below the director's controls](../screenshots/online-tournaments-390.png)
*At 390 px.*

## Contents

- [How to reach it](#how-to-reach-it)
- [Running a Tournament online](#running-a-tournament-online)
- [Go handicaps and backgammon matches](#go-handicaps-and-backgammon-matches)
- [Joining](#joining)
- [The rules](#the-rules)
- [Director in the loop](#director-in-the-loop)
- [The director's controls](#the-directors-controls)
- [Watching](#watching): [Side boards](#side-boards)
- [Results and ratings](#results-and-ratings)
- [What it needs](#what-it-needs)
- [Questions](#questions)

## How to reach it

| Where | What |
|---|---|
| **Clubs** → a Tournament → **Run online…** | The director hands the Tournament to the Bragd server. This shows before Round 1 is paired |
| **Play with Friends** → **Online Tournaments** | The Tournaments of your Clubs on the server, and those you play in. Open one to join it, play, watch or direct it |
| **Play with Friends** → **Invite code** | A guest reads a Tournament's rules and joins |
| **Play with Friends** → **Watch with a code** | Anyone with a public watch code watches, without signing in |
| **Side boards** button, or **B** on a Tournament's page | The other boards, live in a window of their own |

The section shows once a Bragd server address is set and you are signed in, as for the rest of Play with Friends. A Tournament whose Variant you turned off in Settings does not show in the list.

## Running a Tournament online

1. Make the Tournament on the Clubs page as usual: name, pairing system, Rounds and Variant. Do not register players: they join themselves.
2. Click **Run online…**. Fill in the form:

| Field | What it sets |
|---|---|
| **Club on the Bragd server** | The Club on the server whose members may watch and join. You make one, or join one, on Play with Friends |
| **Minutes a player** | One time control for every Game, on the server's clocks |
| **Seconds added a move** | The increment |
| **Minutes to wait for an absent player** | How long a player has once a Round starts. 5 by default |
| **Rated on the Bragd server** | Whether each Game changes the players' [server ratings](../online/play-with-friends.md#clocks-and-ratings). Club ratings change either way |
| **Director in the loop** | Whether the server waits for you before each pairing and forfeit. See [Director in the loop](#director-in-the-loop) |
| **Minutes the server waits for you** | With Director in the loop: how long the server waits before it goes ahead |

3. Click **Run it online**. Your Club's members go along with the Tournament, so that you can link them to their accounts.
4. On Play with Friends → Online Tournaments, open the Tournament. Under **Club members and their accounts**, pick each member's account on the server once. The link is kept for the Club, so every later Tournament has it.
5. Give guests the invite code shown under **Director**.
6. Click **Start: pair Round 1** when everyone has joined.

Every Family the Bragd server plays can run online, with the options set when the Tournament was made: go's handicap games and backgammon's matches too. See [Go handicaps and backgammon matches](#go-handicaps-and-backgammon-matches).

## Go handicaps and backgammon matches

| Option | How the server plays it |
|---|---|
| Go, **Handicap games** | The pairing gives each board its stones, as [over the board](tournaments.md). The weaker player takes Black. With 2 to 9 stones, the Game starts with Black's stones on the star points and White moves first. With 1 stone, Black moves first on an empty board. Either way White's komi is half a point |
| Backgammon, **Matches to (points)** | Each board is a match. The server starts the next game as soon as one ends, until a player has the match's points. The board's result is the match's winner. The game after a player first comes within 1 point of winning is the Crawford game, played with no doubling cube |

The stones go on the star points in the usual order: two opposite corners, the other corners, then the sides, with the centre stone on an odd count from 5.

In a match, each game has the Tournament's full time on both clocks. The board shows the match score, White's first, while the match is on. A player who loses on time, withdraws or forfeits loses the whole match. A director's **Result…** decides the whole match too.

In a rated Tournament each game of a match changes the players' server ratings, as any rated Game.

## Joining

| Who | How |
|---|---|
| A member of the Club | Once a director has linked your account to your member, open the Tournament and click **Join…** |
| A guest | Type the invite code under **Invite code** and click **Read the rules** |

Both see the Tournament's rules first, and join with **I accept the rules: join**. A member plays under their name and rating in the Club file. A guest plays under their account's name, unrated, and goes into the Club file as a guest.

A player who joins after Round 1 is paired from the next Round, as a late entry is over the board. A round-robin, knockout or Scheveningen is closed once Round 1 is paired.

## The rules

These are the rules a player accepts on joining, in the same words as in Bragd:

| Rule | What happens |
|---|---|
| **Time control** | One time control for every Game, on the server's clocks |
| **Rated or casual** | As the director set it |
| **Not there when a Round starts** | After the waiting time (5 minutes unless the director set another), you lose that Game by forfeit, and you sit out later Rounds until you check in again. If neither player is there, both lose |
| **Losing the connection** | Your clock keeps running. If you are not back before your time is out, you lose on time |
| **Withdrawing** | Allowed at any time. A Game under way is resigned, and a Game not yet started is lost. Your Games played count, and later Rounds are paired without you |
| **Chat** | The two players have no Chat during a Game. Spectators have a Chat of their own, which you do not see while your Game is on |
| **Director in the loop** | When it is on, the director sees each pairing and forfeit first, and the server goes ahead after the time set |

"There" means your Bragd says so. While a Tournament's page is open, Bragd tells the server you are there for the Round. You can also click **I'm here**. After a forfeit for absence, click **Check in again** to be paired again.

Your Game shows on Play online, below on the same page, once both players are there. Play it there as any Game on the Bragd server.

## Director in the loop

With **Director in the loop**, the server proposes and waits:

| What | Waits for | Then |
|---|---|---|
| The next Round's pairing, once the last Round has all its results | The minutes you set | The server pairs it |
| A forfeit for a player who is not there | The absence time, then the minutes you set | The server gives the forfeit |

While it waits, the director's panel says what is proposed and how long is left. **Go ahead now** does it at once. You can also change the pairing or the result first, as below. Round 1 is paired when you start the Tournament, without waiting.

Without Director in the loop, the server pairs and forfeits as soon as it is due.

## The director's controls

| Control | What it does |
|---|---|
| **Start: pair Round 1** | Starts the Tournament |
| **Pause** / **Resume** | Paused, no Round is paired and nobody forfeits. Games under way go on. On Resume, absent players get their full waiting time again |
| **Go ahead now** | Pairs the proposed Round, or gives the proposed forfeits, at once |
| **Change pairing…** | Pairs the Round by hand, with a reason, as long as none of its Games has begun. The warnings and the log are those [over the board](tournaments.md#changing-a-pairing) |
| **Result…** | Sets a board's result, with a reason. A Game still on ends with it. A result already in is corrected and logged |
| **Public watch code** | Makes a code anyone can watch with, or takes it away |
| **Club members and their accounts** | Links each member to their account on the Bragd server, once for the Club |

A director can do all of this whenever they are online. If the director deletes their account, the server goes on running the Tournament.

## Watching

Members of the Club, and every player, watch every board of the Round live, with the clocks, and see the standings as they change. Spectators have their own Chat under the boards. A player whose Game is on does not see it, and cannot write in it, until their Game is over.

The Tournament is never open to watchers outside the Club, unless the director makes a public watch code. With the code, anyone watches in Bragd under **Watch with a code**, without signing in. Watching with the code has no Chat.

### Side boards

**Side boards** (or **B** on the Tournament's page) opens a window of its own with the boards of the Round, live, as you would walk round the hall. Put it beside your Game or on a second screen.

![The Side boards window, 720 px wide: three boards of Julehygge's Round 2 in a grid, each with its players and clocks](../screenshots/side-boards-720.png)
*The Side boards window.*

| What | How |
|---|---|
| **Boards shown** | Tick the boards you want to follow |
| The grid | Fits the window: one board a row in a narrow window, more side by side in a wide one |
| Its size | Kept for the next time |
| Its place | Kept for the next time on X11, macOS and Windows. On Wayland the compositor places windows |
| The focus | Updating it never takes the focus from your Game. Opening it does not either, except on Wayland: there the compositor gives each new window the focus, unless a window rule says not to (below) |

The window shows boards and clocks only. It has no Chat and no evaluation. The Bragd server sends no spectators' Chat to a player whose Game is on.

The window's title is always `Bragd – Side boards`, in every language, and its app id is Bragd's own, so a window manager's rule can match it. In niri, for example, this rule in `~/.config/niri/config.kdl` opens it floating, and leaves the focus on your Game:

```kdl
window-rule {
    match title="^Bragd – Side boards$"
    open-floating true
    open-focused false
}
```

In Sway, `for_window [title="^Bragd – Side boards$"] floating enable` and `no_focus [title="^Bragd – Side boards$"]` do the same. Hyprland has rules of the same kind that match on the title.

## Results and ratings

While the director has the Tournament open on the Clubs page, Bragd brings its results into the Club file every 10 seconds. **Bring the results home** does it at once. Each Game between two members updates their Club ratings as soon as it comes home: one rating period for the Games that came together, logged under the Tournament's name in the Club's audit log. Once every Round is played, the Tournament counts as rated, so **Rate** does not rate it twice.

The crosstable, standings and exports (TRF, DSU, PGN, HTML and the bundle) work as they do for any Tournament in the Club file. Server ratings are separate, and change only in a rated Tournament.

## What it needs

- A Bragd server address in **Settings → Online**, and an account there, as for [Play with Friends](../online/play-with-friends.md#what-it-needs).
- For the director: a Club file on this machine, opened on the Clubs page, and a Club on the Bragd server.
- A network connection. Nothing goes to the server until you run a Tournament online, join one or open one.

## Questions

#### Why can a member not join?

A director has not linked their account yet. In the Tournament, under **Club members and their accounts**, pick their account. They must be a member of the Club on the Bragd server first.

#### Can a member link themselves?

No. Only a director links an account to a member. If members linked themselves, anyone in the Club could play under another member's name and rating.

#### What counts as being there?

Your Bragd says so. While the Tournament's page is open, it tells the server you are there for the Round, and you can click **I'm here** yourself. Joining days before is not being there for Round 1.

#### What happens if my connection drops during a Game?

Your clock keeps running on the server. Come back before it runs out and play on. If it runs out, you lose on time, as over the board.

#### Can I play in a Tournament I direct?

Yes. Link your own account to your member, and join as anyone else.

#### Why does the Side boards window open somewhere else each time?

On Wayland the compositor decides where windows go, and Bragd cannot place its own. Use a window rule that matches the title `Bragd – Side boards`, as shown in [Side boards](#side-boards).

#### Why does opening Side boards take the focus from my Game on Wayland?

A Wayland compositor gives a new window the focus, and does not let Bragd hand it back. The `open-focused false` line of the niri rule in [Side boards](#side-boards), or Sway's `no_focus`, keeps the focus on your Game. Once the window is open, its updates never take the focus.

#### Why does White move first in my go Game?

It is a handicap Game. Black, the weaker player, already has stones on the board, so White plays next. With only one stone of handicap there are no stones: Black moves first and White gets half a point of komi.

#### Why is there no doubling cube in this backgammon game?

It is the Crawford game. When a player first comes within 1 point of winning the match, the next game is played without the cube, as in the usual match rules. The cube is back in the game after it.

#### Who sees the spectators' Chat?

Members of the Club and the players whose Game is not on. It is kept on the Bragd server with the Tournament. Watching with a public code shows no Chat.

#### Why does a result take a few seconds to reach the standings?

The server moves every running Tournament on every 5 seconds: it records the results of the Games that ended, the forfeits that are due and the next Round. A paused Tournament waits until the director resumes it. Watching only reads the Tournament, so however many people watch, the server does the same work.

#### Why does watching with a code say it is more than the server allows?

One address may watch with codes about twice a second, so a shared code cannot slow the server down for the players. Bragd asks every 3 seconds, which leaves room for a whole household behind one address. Wait a moment and it goes on.

---
[← Previous: Team Leagues](leagues.md) · [Next: Club arenas →](arenas.md)
