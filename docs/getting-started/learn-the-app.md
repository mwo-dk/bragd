[← README](../../README.md) · [Docs index](../README.md) · [Getting started](README.md)

# Learn the app

Walkthroughs of the flows a new user finds long. A walkthrough opens the page where its feature lives, then points at one control after another: it draws a ring round the control and says, in a panel at the edge of the window, what to do there. Nothing is dimmed or blocked. You press the controls yourself, and pressing the one the ring is on moves the walkthrough on.

<picture><img src="../screenshots/walk-1100.png" alt="Learn the app at 1100 px wide: the Clubs page with a ring round Create Club, and in the bottom corner the panel: Learn the app, step 1 of 7, A first tournament night, what to do, and Previous step, Next step and Leave"></picture>

*A first tournament night, its first step: the ring is on Create Club.*

## How to reach it

| Where | What |
|---|---|
| **F1**, at the top | *Learn the app*: one button per walkthrough, with how many steps it has, the step it goes on at, or that it was done |
| **F1**, under a feature | **Walk me through it**, for a feature that has a walkthrough |
| A tour card, and its card in *What's new* | **Walk me through it** ([What's new](whats-new.md)) |

It is in F1 → Features as *Learn the app* (`walkthroughs`), and its Tip suggests it to someone who has not started one.

## The walkthroughs

| Walkthrough | Opens | Steps |
|---|---|---|
| A first tournament night | Clubs | Create a Club, add its members, create the Tournament, add the players, open Rounds, pair the first Round, enter the results |
| Import a database and find its duplicates | Databases | Files, open the database, import it into a Library, Libraries, Duplicates, Dedupe now |
| Add an Engine | Engines | The Engines Bragd can fetch, adding a program of your own, the Engine for each Variant |
| Pair a Peer | Settings → Peers | Show a code on the other machine, look around or type its address, type the code and pair, the paired machines |
| Play with Friends | Settings → Online | Play with Friends in the sidebar, sign in, ask a friend, an invite code, your Games |

Only the walkthroughs of features you can reach show: Play with Friends needs a Bragd server address, and a walkthrough of a feature of Game families that are all off is left out ([Game families and Variants](game-families.md)).

## How a walkthrough works

| Control | What it does |
|---|---|
| The control with the ring | Does what it always does, and moves on to the next step |
| **Next step** | Moves on without pressing it, for a step that only shows something |
| **Previous step** | Goes back one step |
| **Done**, on the last step | Ends the walkthrough |
| **Leave**, or **Esc** in the panel | Ends it where it is: F1 shows the step it goes on at |

The panel sits in the bottom corner and moves to the top while the control is in the lower part of the window, so it never covers it. When a step's control is not on the page yet (a Tournament not opened, a sign-in not done), the panel says so, and the steps before lead to it; **Go back to where it starts** opens the walkthrough's page again.

## What it needs

Nothing. Walkthroughs are part of the app.

## Settings and config.toml

None. What you reached is counted in `state.json` ([Files on disk](../reference/files.md)).

## Questions

#### Does a walkthrough do anything for me?

No. It points and explains. Every Club, Tournament, import or pairing is made by your own press of its control, as without the walkthrough.

#### Why does it not darken the rest of the window?

So you can see and use everything while it runs. A walkthrough that hid the page would teach a page you never see.

#### What if a screen changes in a new version?

Each step names its control, and a test fails when a step's control is no longer on any page, so a walkthrough is fixed in the same change that moves its control.

#### Is my progress sent anywhere?

No. The steps you reached are counted in `state.json` on this machine, as a usage signal, and nothing else is kept.

---
[← Previous: Tips](tips.md) · [Next: Play →](../play/README.md)
