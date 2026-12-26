[← README](../../README.md) · [Docs index](../README.md) · [Reference](README.md)

# Privacy

Bragd sends nothing unless you ask, with one exception: the update check, which you can turn off. There is no telemetry, no account and no crash report. This page lists every request Bragd can make, when it makes it, and how to stop it. In F1 → Features the update check is the entry `update`.

![Settings at Privacy and updates: the switch Check for a new version with its hint](../screenshots/settings-privacy-1100.png)
*Settings → Privacy and updates.*

## Contents

- [What can leave the machine](#what-can-leave-the-machine)
- [The Bragd server](#the-bragd-server)
- [The update check](#the-update-check)
- [Links that open your browser](#links-that-open-your-browser)
- [Settings and config.toml](#settings-and-configtoml)
- [Questions](#questions)

## What can leave the machine

| What | When | What is sent | To | How to stop it |
|---|---|---|---|---|
| Update check | At start, then once a day, while on | A request for the newest version, with `bragd/<version>` as the user agent | GitHub, or this copy's channel ([below](#the-update-check)) | *Check for a new version* off (`updates.check`) |
| Source downloads | On the schedule of each Source you turned on, or *Fetch now* | Requests for the files | The Source's address, such as `theweekinchess.com` for TWIC, or your custom URL | Leave the Source off. Every Source starts off ([Sources](../knowledge/sources.md)) |
| Rating lists | Once a month, for each rating list you turned on (in the wizard or under Sources), or *Fetch now* | Requests for the list's file | `ratings.fide.com`, `turnering.skak.dk`, `rating.englishchess.org.uk` | Leave the list off. Every list starts off ([Rating lists](rating-lists.md)) |
| Tablebase sizes | When you press **Show size** | A request for one small list of file sizes | `tablebase.lichess.ovh` | Do not press it |
| Tablebase downloads | When you press **Download**, or **Done** in the wizard with Syzygy ticked | Requests for the files | `tablebase.lichess.ovh` | Untick Syzygy in the wizard; do not press Download ([Tablebases](../engines/tablebases.md)) |
| Tablebase lookups | Only after you turn on *Ask Lichess for tablebase positions*: in Analyse, for a chess position of seven pieces or fewer that your tables do not cover | The position, as a FEN | the Lichess tablebase API, `tablebase.lichess.ovh` | Leave *Ask Lichess for tablebase positions* off (`tablebases.online`). It starts off. The wizard's Knowledge step and a hint on entering chess offer it ([Tablebases](../engines/tablebases.md#when-is-the-lichess-fallback-offered)) |
| Engine images | When you press **Get it** on an Engine's card | A pull of the pinned image | `ghcr.io` | Do not press it, or turn off `engines.containers`. No image is published yet ([Engine container images](../engines/container-images.md)) |
| Pikafish's evaluation network | When you press **Agree and download** under its licence on the Engines page | A request for Pikafish's release archive | `github.com`, Pikafish's release | Do not press it. An installed Pikafish needs none ([Engine container images](../engines/container-images.md#why-does-the-pikafish-image-need-a-download-of-its-own)) |
| Language model | When you press **Translate** on a comment, or **List models** in *Settings → Language model* | The comment's text, or a request for the model list, with your key when you saved one | The address you set. Ollama, Lemonade and LM Studio found on this machine keep everything on it. An address off this machine is used only after you agree to it once | Leave the language model off. It starts off ([Language model](../knowledge/language-model.md)) |
| Lichess | When you sign in, and while *Play on Lichess* is open and signed in | Your sign-in happens on Lichess's own page in your browser. Then, with your token: your moves, seeks, challenges, offers and, while chat is on, your chat lines | `lichess.org` | Do not sign in, or press **Sign out** ([Playing online](../online/playing-online.md)) |
| Lishogi | When you sign in, and while *Play on Lishogi* is open and signed in | The same as for Lichess | `lishogi.org` | Do not sign in, or press **Sign out** ([Playing on Lishogi](../online/lishogi.md)) |
| OGS | When you sign in, and while *Play on OGS* is open and signed in | The same as for Lichess, over OGS's realtime socket, and your agreement to the score | `online-go.com` | Do not sign in, or press **Sign out** ([Playing on OGS](../online/ogs.md)) |
| Bragd server | When you sign in or make an account, and while *Play with Friends* is open and signed in. The address is the makers' server, `https://bragd.mwo.dk`, from the start; nothing is sent while it is empty | Your email and password, or a provider's sign-in in your browser; then your name, Friends, requests, blocks, reports, Clubs, seeks, challenges, moves and the time each took, your ratings, and your Chat lines while both of you have Chat open. While you are signed in, Bragd listens on your own Supabase Realtime topic for the server's word that one of your Games changed. For a Call with a Friend: the offers and network addresses that bring your two machines together, over Supabase Realtime; the sound and picture go directly to your Friend, or through the Bragd server's TURN relay, encrypted end to end, and are never recorded | The address in *Settings → Online*: Bragd's game service, and Supabase Auth in the EU, run by Supabase Inc ([below](#the-bragd-server)) | Leave the address empty, do not sign in, or press **Sign out** ([Play with Friends](../online/play-with-friends.md)) |
| Peers | While *Let my other machines pair with this one* is on: an mDNS announcement, a pairing, **Look around**, **Check again**, opening *Settings → Peers*, **Unpair**, every minute's sync, and the shared queue | The announcement: this machine's name, key and port, on the home network. To a paired machine only, over TLS with its pinned key: this machine's name and Bragd version, the Position store's new rows, what the Helper works on, whether a language model is ready, and the jobs of the shared queue: their positions, or a comment's text to translate ([Sharing between Peers](../peers/sharing.md)) | Your own machines: the home network, or an address you typed | Leave Peers off. They start off ([Pairing your machines](../peers/peers.md)) |

An Engine Bragd runs from an image has no network at all. An installed Engine is your own program: Bragd gives it no network rules.

## The Bragd server

The Bragd server is run by Bragd's makers. It is Supabase, hosted on Supabase's free plan in an EU region, and Bragd's own game service on a server in Germany. Supabase Inc processes the data on the makers' behalf: your account (email, and the sign-in provider's name for you if you use one), your name, your Friends, blocks, reports and Clubs, your seeks, your Games and your ratings. It is used for nothing else.

A report goes to the operator alone; a report made from an [open arena](../clubs/open-arenas.md#reporting-a-player) is also read by the server's moderators, accounts the operator named. A player may make 20 reports a day.

**Deleting your account.** *Delete my account* at the foot of *Play with Friends* deletes your account on the Bragd server at once ([Deleting your account](../online/play-with-friends.md#deleting-your-account)). Nothing is left with your account's id. Three things stay with the other players and the operator, without your id, because they are theirs as much as yours:

| What | What happens to it |
|---|---|
| Your sign-in (Supabase Auth: email, provider) | Deleted |
| Your name, Friends, requests, invite codes, blocks, Club memberships | Deleted |
| Clubs you made | Passed to another member, who then hands out the code. A Club with no other member is deleted |
| Reports you made | Deleted |
| Reports about you | Kept for the operator, with the name you had, so deleting an account does not wipe what others reported |
| Your Chat lines | Deleted, except in a finished Game you leave to the other player where you both ticked *Keep*: there your lines stay, from *Deleted player* |
| Your seek and your ratings | Deleted |
| Your Games and their moves | Deleted. If you tick *Leave my finished Games to the other players*, the Games that ended stay with the other player, with your side shown as *Deleted player*. A Game under way first ends as your resignation, and a rated one is rated |
| Call signals, and the server's word to you that a Game changed | Deleted where the server allows; Supabase Realtime drops them within days anyway |

Bragd then signs out and removes the sign-in from your keychain. Backups of the Bragd server's database, kept on the operator's Storage Box, still hold the account for up to 30 days after you delete it, when the backups are deleted; they are never restored for anything but recovering the server.

## The update check

The check asks for one small file and reads a version number from it. It never downloads or installs an update. When a newer version is out, a notice names it with the command that upgrades your copy.

| Installed from | Asks |
|---|---|
| GitHub release, install script, Homebrew, our Nix flake | `api.github.com`, the latest release of `mwo-dk/bragd` |
| WinGet | The package's folder in `microsoft/winget-pkgs` on GitHub, then GitHub's release |
| Flathub | The app's manifest in `flathub/io.github.mwo_dk.Bragd` on GitHub, then GitHub's release |
| nixpkgs | The package file in `NixOS/nixpkgs` on GitHub, then GitHub's release |
| FreeBSD's `pkg` | The port's Makefile on this quarter's branch of `freebsd/freebsd-ports` on GitHub, then GitHub's release |
| OpenBSD's `pkg_add` | The port's Makefile in `openbsd/ports` on GitHub, then GitHub's release |
| pkgsrc's `pkgin` | The package's Makefile in `NetBSD/pkgsrc` on GitHub, then GitHub's release |
| The AUR | `aur.archlinux.org`, the versions of `bragd` and `bragd-bin`, then GitHub's release |

When the channel cannot be asked, GitHub's answer is used, and the notice says the channel may not have the version yet. That is one request a day, two at most. Each waits at most 5 s, and no answer means no news.

The check uses your system's certificate store, so it works behind a proxy your system trusts. So do Source downloads, tablebase downloads and the Lichess tablebase API, and each gives up on a connection that sends nothing for two minutes.

## Links that open your browser

These open a page in your browser. Bragd itself sends nothing:

- *Show me* in F1 → Features opens the feature's page on GitHub.
- *Suggest a better translation* opens a new GitHub issue, with the language, the version and the text to mend filled in. Nothing is sent until you submit it there.
- The install wizard's links to Engine download pages and to online servers.

## Settings and config.toml

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Check for a new version | `updates.check` | `true` | Ask this copy's channel for the newest version at start and once a day |
| Ask Lichess for tablebase positions | `tablebases.online` | `true` | Send a position your tables do not cover to the Lichess tablebase API |
| Pull an Engine that is not installed | `engines.containers` | `true` | Allow pulling an Engine's image when you ask |

Setting `BRAGD_OFFLINE` in the environment also stops the update check, every tablebase download and lookup, the network download and every Source fetch ([Command line](command-line.md#environment-variables)).

## Questions

#### Does Bragd send my games anywhere?

No. Games, Libraries and Slices stay on your machine. Only a single position goes out, to the Lichess tablebase, and only while that switch is on.

#### Does the update check send anything about me?

It sends an ordinary web request with `bragd/<version>` as its user agent. GitHub sees your address, as with any web request. Nothing else is sent.

#### Can I turn everything off at once?

Turn off *Check for a new version* and *Ask Lichess for tablebase positions*, and leave every Source off. Bragd then makes no request unless you press a download button.

#### What will online play send?

Only what playing needs: your moves, seeks, challenges, offers, and chat lines while chat is on. Signing in is per server, on the server's own page, and the token is kept in your system's keychain only ([Playing online](../online/playing-online.md)). On the Bragd server you sign in with your email or a provider, and its data is processed by Supabase Inc ([The Bragd server](#the-bragd-server)).

#### Is the Helper a server others can reach?

No. It listens on a socket in your own data folder, readable by you only. On Windows it listens on a loopback port with a token, which only this machine can reach.

---
[← Previous: File formats](file-formats.md) · [Next: Rating lists →](rating-lists.md)
