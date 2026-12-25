[← README](../../README.md) · [Docs index](../README.md) · [Online](README.md)

# pychess.org

pychess.org plays xiangqi, janggi, shogi and many fairy chess Variants. Bragd cannot play there from its own board, and the install wizard links the website instead. This page says why, so nobody has to find out again. It was last checked against pychess.org's own source (github.com/pychess/pychess-variants) on 22 December 2026.

## What pychess.org offers

| What another app needs | pychess.org |
|---|---|
| A sign-in for apps (OAuth) | For identity only. Since December 2026 an app can ask "Sign in with PyChess", but the token it gets lasts five minutes, carries no scope, and is good only for learning the player's name |
| A way to play as a person | None. Seeks, challenges and moves go over its own website's socket, signed in by the browser's session cookie |
| A documented, stable API | Only a bot API: its tokens are for engine accounts (`bot:play`) or for lending an engine to analysis (`engine:write`). A bot account cannot seek or challenge, and an account that has played a Game cannot become one |
| Terms that allow other apps | Automation only "where the site explicitly supports" it |

Driving the website's socket with a copied cookie would be scraping an undocumented protocol, against its terms. Bragd does not do that.

## What would change it

pychess.org giving its app sign-in a scope for a person's own Games, and an API to play them, as Lichess's Board API is. A sign-in that only names the player is not enough. Then pychess.org gets its own page here, as [Lishogi](lishogi.md) has.

## Questions

#### Can I play xiangqi or janggi online from Bragd?

Yes, on Bragd's own server: [Play with Friends](play-with-friends.md) plays every Family, xiangqi and shogi among them. To meet the players on pychess.org, play there in your browser.

#### Can Bragd fetch my pychess Games?

Not yet. pychess.org exports a player's Games only to that player's browser session, and no token, not even one from its new app sign-in, can ask for them. Sources lists pychess without a box to tick until it can. To have them now, export them yourself ([Sources](../knowledge/sources.md#why-can-i-not-tick-pychess)).

#### Can Bragd's Engines play on pychess.org as a bot?

pychess.org's bot API would allow it for a new account made for the purpose, but that is not playing yourself, and Bragd does not offer it.

---
[← Previous: Play with Friends](play-with-friends.md) · [Next: Reference →](../reference/README.md)
