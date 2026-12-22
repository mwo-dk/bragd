[← README](../../README.md) · [Docs index](../README.md) · [Getting started](README.md)

# The install wizard

On the first start Bragd opens the install wizard: six short steps in a frame over the window. Every step can be skipped, and each one names the Settings area that holds the same choices. Closing the wizard in any way (**Done**, **×** or **Esc**) counts as having seen it, and it does not open by itself again.

![The install wizard's Welcome step: the languages by their own names on the left, Theme and Board theme swatches in the middle, a preview on the right](../screenshots/wizard-welcome-1100.png)
*Step 1, Welcome: language, Theme and Board theme, with a preview.*

![Step 2, Your games: the question Which games do you play? and one button per Family, Only Chess to Only Senet, then Several…, and under them one Learn button per Family, Learn Chess to Learn Senet](../screenshots/wizard-games-1100.png)
*Step 2, Your games: one click picks a single Family.*

| Step | What you choose | Settings area |
|---|---|---|
| 1 Welcome | Language (each by its own name), Theme and Board theme, with a preview | Look |
| 2 Your games | *Which games do you play?* One click on *Only Chess* (or any other Family) keeps that one and turns the rest off. *Several…* shows a switch for every Family and Variant. Under them, *Learn Chess* (one button per Family that is on) opens [Learn to play](../play/learn.md) for that Family once the wizard is done or closed | Game families |
| 3 Engines | Nothing: it shows the Engines found on this machine for each Family that is on, or that Bragd's own Bot plays it | Engines |
| 4 Knowledge | Downloads: TWIC every week and Syzygy 3–5 pieces (about 1 GB) are ticked; the others are listed with their sizes. Of the rating lists, FIDE's and your own federation's are listed; the other federations' wait under **More lists**. One line names the Sources coming later. While chess is on, *Ask Lichess for tablebase positions* is offered too, off until you tick it. The line under the step names where to change them: each Family's *Databases → Sources*, and *Settings → Online* and *Tablebases* for the Lichess switch | Databases → Sources, Online |
| 5 Online | **Sign in to Lichess**, **Sign in to Lishogi** and **Sign in to OGS**, each while its Family (chess, shogi, go) is on ([Playing online](../online/playing-online.md)). It links pychess.org, which Bragd cannot play on, when one of its Families is on | Online, when it has a setting for your Families |
| 6 Helper | *Start with my session* | Knowledge |

Choices in steps 1, 2 and 6 are saved at once, as in Settings. Nothing is downloaded until you press **Done** on the last step, which lists what will happen. Then Bragd turns the chosen Sources on in the Helper, starting the Helper if none runs, and starts the Syzygy download. **Skip** on step 4 unticks every download. Each download shows its size for one fetch and how often it comes, as on the Sources page: *about 45 MB a month*. A Source whose first fetch takes a whole archive, such as KGS or PGN Mentor, says *about 185 MB the first time, then only what is new* instead. When the chosen games have nothing to download yet, step 4 says so instead of a total. The wizard adds up the sizes and warns when the downloads would leave less than 5 GB free on the disk that holds Bragd's data. A single Source of 10 GB or more carries its own warning.

![The Knowledge step: TWIC and Syzygy 3–5 ticked and marked Recommended, Ask Lichess for tablebase positions unticked with where positions go, FIDE's rating list unticked, More lists folded, the line naming the Sources coming later, and the total under the list](../screenshots/wizard-knowledge-1100.png)
*Step 4, Knowledge: each download with its size, and the total.*

![The Helper step: the Start with my session switch, and the list of what Done will do](../screenshots/wizard-helper-1100.png)
*Step 6, Helper: Start with my session, and what Done does.*

## How to reach it

- It opens by itself on the first start, when Bragd finds no record that you have seen it.
- *Settings → Overview → Run the install wizard again* opens it once more.
- In the wizard: **Next** and **Back** move between steps, **Skip** goes on without the step's choices, **Done** on the last step finishes, and **×** or **Esc** closes it.
- The keyboard stays in the wizard while it is open: it starts on the step's text, and **Tab** goes round the wizard's own buttons and fields only. A click beside the wizard closes nothing.
- Each step's *You can change this later in Settings → …* link closes the wizard and opens that area.

## What it needs

Nothing. The Engines step looks for Engines the way Play does: the path given on a Family's Engines page (`engines.paths`) first, then the programs on the PATH. It lists those it finds with their paths, and sums up the rest in a line or two per Family: how many can be pulled as sealed images, and how many you must install yourself. A Family's Engines page names each one and where to get it. The Knowledge step asks the Helper for its Sources and the system for the free space on the data disk.

## Settings and config.toml

The wizard writes the same keys as Settings.

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Language | `language` | `"auto"` | Step 1 |
| Theme | `look.theme` | `"racing-green-dark"` | Step 1 |
| Board theme | `look.board_theme` | `"racing"` | Step 1 |
| Game families and Variants | `families.family`, `families.variant` | all on | Step 2 |
| Start with my session | `helper.start_with_session` | `false` | Step 6 |

That the wizard has been seen is kept in `state.json` in Bragd's data folder ([Files on disk](../reference/files.md)), not in `config.toml`.

## Questions

#### Does the wizard download anything before I press Done?

No. Steps 1 to 6 only save settings. The downloads you ticked start when you press **Done** on the last step.

#### What does "Coming later" name?

The Sources of your Game families that this version cannot fetch yet, in one line under the downloads you can choose. For chess it is LumbrasGigaBase and pychess. They have no box to tick, here or under Sources, which lists them all the same. LumbrasGigaBase is one to download by hand and open as a file ([why](../knowledge/sources.md#why-can-i-not-tick-lumbrasgigabase)).

#### Which Themes are on the Welcome step?

Six as swatches: Racing green (dark), Racing green, Light, Dark, Paper white and Nord. The list under them holds all 30 and your own ([Themes](../look/themes.md)).

#### I closed the wizard by mistake. How do I get it back?

*Settings → Overview → Run the install wizard again*. What you chose before is kept. The Knowledge step starts again with the recommended downloads ticked.

#### Why does the Engines step say some Engines have no sealed image?

Bragd builds no image of some Engines, such as Igel and YaneuraOu: install them on the machine. Every other Engine can be pulled as a sealed image with podman or docker from its Family's Engines page ([Engine container images](../engines/container-images.md)).

#### Why does the Engines step not list every Engine?

So the Engines you have stand out. It names those it found, and counts the rest. The Family's Engines page in the sidebar lists every one, with *Get it* or a link to its site.

#### I picked Only Chess. How do I add go?

Tick it in *Settings → Game families*, or run the wizard again and choose *Several…*. Nothing of go was deleted while it was off.

#### Where did the Syzygy download go?

Into the folder in *Settings → Knowledge → Tablebase folder*, or `tablebases` in Bragd's data folder when that is empty. The wizard's download does not show its progress yet. The [Tablebases](../engines/tablebases.md) page can download the same sets with progress and **Stop**.

---
[← Previous: Installing Bragd](install.md) · [Next: Game families and Variants →](game-families.md)
