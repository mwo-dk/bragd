[← README](../../README.md) · [Docs index](../README.md) · [Reference](README.md)

# Rating lists

Bragd can download rating lists so you can find players by name or ID at check-in. Downloads are opt-in and Bragd shows the size before it fetches anything. Once you agree in the wizard, the Helper fetches the lists you chose every month (see [Clubs](../clubs/clubs.md)). This page records, for FIDE and for each national federation, where the list is, what format it has, what it contains, what terms apply and how often it changes. Every URL was fetched on 2026-11-01; the Dutch, Japanese and Greek ones, and the reasons under [Lists Bragd does not fetch](#lists-bragd-does-not-fetch), on 2026-12-22.

## Contents

- [The lists Bragd fetches](#the-lists-bragd-fetches)
- [FIDE](#fide)
- [Denmark (DSU)](#denmark-dsu)
- [Canada (CFC)](#canada-cfc)
- [Finland (SShL)](#finland-sshl)
- [New Zealand (NZCF)](#new-zealand-nzcf)
- [Sweden (SSF)](#sweden-ssf)
- [Czechia (ŠSČR)](#czechia-šsčr)
- [Colombia (FCA)](#colombia-fca)
- [Netherlands (KNSB)](#netherlands-knsb)
- [Japan (JCA)](#japan-jca)
- [Greece (ΕΣΟ)](#greece-εσο)
- [Lists Bragd does not fetch](#lists-bragd-does-not-fetch)
- [Other federations](#other-federations)
- [Questions](#questions)

## The lists Bragd fetches

Each is a Source of its own on the Sources page (chess's Databases item), off until you turn it on, fetched whole once a month. The players go into `rating-lists.sqlite` in Bragd's data folder ([Files on disk](files.md)), replacing that list's players from the month before.

| Source | List | About | What Bragd keeps of each player |
|---|---|---|---|
| FIDE | `players_list.zip` | 45 MB | FIDE ID, name, federation, title, standard, rapid and blitz ratings, birth year |
| DSU | the CSV of *Alle medlemmer* | 0.5 MB | DSU number, name, club, title, DSU standard, rapid and blitz ratings, birth year, FIDE ID |
| ECF | `rating-list/csv` | 4.5 MB | ECF code, name, nation, club, title, revised standard, rapid and blitz ratings, FIDE ID |
| CFC | `cfc-ratings.csv` | 5.4 MB | CFC ID, name, standard and rapid ratings, FIDE ID |
| SShL | `selolista.csv` | 0.75 MB | SShL ID, name, nationality, club, title, national standard and rapid ratings, birth year, FIDE ID |
| NZCF | `nz_ratings.json` | 0.9 MB | NZCF ID, name, federation, club, title, NZCF standard and rapid ratings, birth year, FIDE ID |
| SSF | the API's list for today's date | 1 MB | SSF ID, name, club, title, standard, rapid and blitz ratings, birth year, FIDE ID |
| ŠSČR | `lok_sm_cz.xls` | 4.8 MB | ŠSČR ID, name, federation, club, title, national standard rating, birth year, FIDE ID |
| FCA | the CSV its Elo page links to | 2.1 MB | FCA ID, name, league, title, national rating, FIDE rapid and blitz ratings, birth year, FIDE ID |
| KNSB | `KLASSIEK.zip`, `RAPID.zip` and `SNEL.zip` | 0.8 MB | KNSB number, name, title, federation, KNSB standard, rapid and blitz ratings, birth year |
| JCA | the XLSX its newest rating post links to | 0.1 MB | JCA ID, name, JCA standard and rapid ratings |
| ΕΣΟ | the zip its newest Elo post links to | 3.9 MB | ΕΣΟ ID, name, federation, club, national rating, birth year, FIDE ID |

The others are not fetched, each for the reason in [Lists Bragd does not fetch](#lists-bragd-does-not-fetch).

## FIDE

FIDE publishes one list for every federation. It is the only list that covers all the countries in the table below, so it is the base for every other source.

| File | Format | Size (zip) | Verified 2026-11-01 |
|---|---|---|---|
| [players_list.zip](https://ratings.fide.com/download/players_list.zip) | Combined list (standard, rapid, blitz), fixed-width TXT | 45.1 MB | 200 |
| [players_list_xml.zip](https://ratings.fide.com/download/players_list_xml.zip) | The same, XML | 51.1 MB | 200 |
| [players_list_legacy.zip](https://ratings.fide.com/download/players_list_legacy.zip) | Combined, without unrated players, TXT | 44.9 MB | 200 |
| [players_list_xml_legacy.zip](https://ratings.fide.com/download/players_list_xml_legacy.zip) | The same, XML | 50.5 MB | 200 |
| [standard_rating_list.zip](https://ratings.fide.com/download/standard_rating_list.zip) | Standard only, TXT | 13.4 MB | 200 |
| [standard_rating_list_xml.zip](https://ratings.fide.com/download/standard_rating_list_xml.zip) | Standard only, XML | 14.5 MB | 200 |
| [rapid_rating_list.zip](https://ratings.fide.com/download/rapid_rating_list.zip) | Rapid only, TXT | 11.4 MB | 200 |
| [rapid_rating_list_xml.zip](https://ratings.fide.com/download/rapid_rating_list_xml.zip) | Rapid only, XML | 12.3 MB | 200 |
| [blitz_rating_list.zip](https://ratings.fide.com/download/blitz_rating_list.zip) | Blitz only, TXT | 7.7 MB | 200 |
| [blitz_rating_list_xml.zip](https://ratings.fide.com/download/blitz_rating_list_xml.zip) | Blitz only, XML | 8.2 MB | 200 |

The download page is [download_lists.phtml](https://ratings.fide.com/download_lists.phtml) (200).

- **Updated:** monthly. The files for the 1 November 2026 list were built on 31 October 2026 (`Last-Modified: Sat, 31 Oct 2026 22:03:26 GMT`). The page archive goes back to February 2015.
- **Licence:** none stated. The page footer says "© 2026 FIDE International Chess Federation. All Rights Reserved." and "No part of this site may be reproduced, stored in a retrieval system or transmitted in any way or by any means ... without the written permission of FIDE International Chess Federation."
- **Size unzipped:** `players_list.zip` holds one file, `players_list_foa.txt`, 319.7 MB with 1,949,164 lines.
- **Encoding:** the first 2,000 bytes are plain ASCII. Lines end in CR LF. Each line is 161 characters.

The first line of `players_list_foa.txt` is the header:

```
ID Number      Name                                                         Fed Sex Tit  WTit OTit           FOA SRtng SGm SK RRtng RGm Rk BRtng BGm BK B-day Flag
```

The columns are fixed-width. Positions count from 1:

| Field | Start | End | Meaning |
|---|---|---|---|
| ID Number | 1 | 15 | FIDE ID |
| Name | 16 | 76 | "Surname, Given names" |
| Fed | 77 | 80 | Federation, three letters |
| Sex | 81 | 84 | M or F |
| Tit | 85 | 89 | Title |
| WTit | 90 | 94 | Women's title |
| OTit | 95 | 109 | Other titles |
| FOA | 110 | 113 | FIDE online arena title |
| SRtng | 114 | 119 | Standard rating |
| SGm | 120 | 123 | Standard games this period |
| SK | 124 | 126 | Standard K-factor |
| RRtng | 127 | 132 | Rapid rating |
| RGm | 133 | 136 | Rapid games |
| Rk | 137 | 139 | Rapid K-factor |
| BRtng | 140 | 145 | Blitz rating |
| BGm | 146 | 149 | Blitz games |
| BK | 150 | 152 | Blitz K-factor |
| B-day | 153 | 158 | Birth year |
| Flag | 159 | 161 | Flags (one letter; the file does not explain them) |

The columns were read from the header and 30 data lines. The meaning of the Flag letters is not written in the file. The XML files were not opened. The XML download page says the fields are the ones in the legend: "STD/SRTNG - Standard rating", "RPD/RRTNG - Rapid rating", "BLZ/BRTNG - Blitz rating".

## Denmark (DSU)

Dansk Skak Union (DSU) has no file called "ratingliste" and no folder of downloads. Its tournament system, `turnering.skak.dk`, makes the list on request. The page [Alle medlemmer](https://turnering.skak.dk/ClubAndMembers/AllMembers) (200) has four buttons: PDF, CSV, RTF and HTML. The CSV button is the one a program can use.

| Item | Value |
|---|---|
| URL | `https://turnering.skak.dk/ClubAndMembers/AllMemberReport?memType=ActiveMembersAjax&format=csv` |
| Verified | 2026-11-01, 200 |
| Served as | `Content-Disposition: attachment; filename=medlemmer.csv`, `Content-Type: plain/txt` (not a standard type) |
| Size | 523 KB, 4,786 players |
| Encoding | ISO-8859-1 (Latin 1), lines end in CR LF |
| Separator | semicolon, every field in double quotes |
| Updated | live: the file is built when you ask. The DSU rules name no publication day. The rules say tournaments "skal tilstræbes beregnet i kronologisk rækkefølge" (should be calculated in date order) |
| Licence | none stated. The page footer says "© 2014-2020 Copyright Dansk Skak Union" |

The first line is `""` (an empty quoted field). The second line is the header:

```
"Nr";"Født";"Alder";"Navn";"Klub";"Titel";"Rat.";"Hur.";"Lyn";"Fide";"Nr";"K"
```

(In the file the `ø` of `Født` is in Latin 1.)

| Column | Meaning |
|---|---|
| Nr | DSU member number, nine digits |
| Født | Birth year |
| Alder | Age this year |
| Navn | Full name, "Given names Surname" |
| Klub | Club name |
| Titel | FIDE title, empty for most players (182 of 4,786 have one) |
| Rat. | DSU standard rating |
| Hur. | DSU rapid rating (hurtigskak) |
| Lyn | DSU blitz rating (lynskak) |
| Fide | FIDE standard rating |
| Nr (second) | FIDE ID |
| K | K-factor (no description on the page; the values seen are 10, 20, 40 and empty for 1,793 players) |

A second CSV exists for Danish FIDE members: the same URL with `memType=ActiveFideMembersAjax` (link found on [Fide medlemmer](https://turnering.skak.dk/ClubAndMembers/ActiveFideMembers), 200). It was not downloaded. Its columns were not read.

Personal data: the file has name, birth year, age and club for every player, which goes beyond name, ID, club and rating.

The list holds the active members only. The rules say a player whose last rated result is more than three years old leaves the list (see the [rating rules, 24 June 2025](https://love.skak.dk/wp-content/uploads/sites/3/Ratingreglementet-20250624.pdf), 200). The rules also set a minimum of 1200. A rating of a returning player is stored and used again.

## Canada (CFC)

| Item | Value |
|---|---|
| URL | [`https://files.chess.ca/data/cfc-ratings.csv`](https://files.chess.ca/data/cfc-ratings.csv), from the Data Files box of the [organisers page](https://www.chess.ca/en/organizers/) |
| Verified | 2026-11-01, 200 |
| Size | 5.4 MB, 96,896 rows; 55,750 with a CFC rating, 10,654 with a FIDE ID |
| Encoding | UTF-8, lines end in CR LF, comma separated, a field holding a comma is quoted |
| Updated | Not stated; the file was last changed on 30 Oct 2026 |
| Licence | None stated. `robots.txt` allows every agent |

The header is `cfc_id,name_first,name_last,cfc_expiry,cfc_rating,cfc_rating_rapid,fide_id,city,province,sex`. The second row is not a player: its `cfc_id` is `-100` and its `name_first` holds the list's date. A rating or FIDE ID of `0` means none. Lapsed members stay in the list. The organisers page labels the link `cfc-ratings.zip`, which answers 404; the file is the `.csv` beside it.

## Finland (SShL)

| Item | Value |
|---|---|
| URL | [`https://www.shakki.net/selo/selolista.csv`](https://www.shakki.net/selo/selolista.csv), "koko lista CSV-muodossa" on the [rating page](https://www.shakki.net/selo/) |
| Verified | 2026-11-01, 200 |
| Size | 740 KB, 12,070 players; 3,527 with a FIDE ID |
| Encoding | ISO-8859-1 (Latin 1), lines end in CR LF, `;` separated, every line ends in a `;` |
| Updated | Irregular; the national list was dated 30 Oct 2026, the rapid list 23 Oct 2026 |
| Licence | None stated |

The header is `id;fide_id;titteli;sukunimi;etunimi;seura;selo;selopelejä;selovuosi;pelo;pelopelejä;pelovuosi;elo;sukupuoli;kansallisuus;syntvuosi;lisenssi;`. `selo` is the national standard rating and `pelo` the rapid one; `elo` is the FIDE rating. `titteli` holds Finnish titles (such as ME and KvM) as well as FIDE's.

## New Zealand (NZCF)

| Item | Value |
|---|---|
| URL | [`https://compete.newzealandchess.co.nz/wp-content/uploads/2024/10/nz_ratings.json`](https://compete.newzealandchess.co.nz/wp-content/uploads/2024/10/nz_ratings.json), the file the [ratings page](https://compete.newzealandchess.co.nz/new-zealand-ratings-list/) draws its table from |
| Verified | 2026-11-01, 200 |
| Size | 871 KB, 4,036 players; 2,445 with a FIDE ID |
| Encoding | UTF-8, one line |
| Updated | Four times a year; the file is replaced in place (last changed 21 Oct 2026) |
| Licence | None stated. `robots.txt` asks for 10 seconds between requests; Bragd makes one a month |

The file is an array of objects whose values are all strings: `surname`, `name`, `fed`, `year`, `title`, `fide`, `nzcf`, `club`, `nzcf_standard`, `nzcf_rapid`, `fide_standard`, `fide_rapid`. An empty value or `0` means none. The CSV and JSON buttons on the page make their file in the browser from this one. The address names a 2024 upload folder: if the NZCF moves the file, the fetch fails and the Sources page says so.

## Sweden (SSF)

| Item | Value |
|---|---|
| URL | `https://member.schack.se/public/api/v1/ratinglist/federation/date/{date}/ratingtype/1/category/0`, from the [documented public API](https://member.schack.se/swagger-ui/index.html). Bragd puts today's date in place of `{date}` |
| Verified | 2026-11-19, 200 |
| Size | 950 KB, 3,345 players, all with a FIDE ID |
| Encoding | UTF-8 JSON |
| Updated | Monthly. Any date gives the list in force on that date: 2026-11-19 gives the list of 1 Nov 2026 |
| Licence | The [terms](https://halvarsson.no-ip.com/wordpressssf/publikt-api/anvandarvillkor/) allow use in other products, commercial use included, if the source is named. Bragd names the Swedish Chess Federation on the Sources page |

The file is an array of players: `id`, `firstName`, `lastName`, `birthdate` (a year), `fideid`, `club`, and `elo`, holding `rating`, `rapidRating`, `blitzRating` and `title`. A rating of 0 means none. Rating type 1 is standard play; types 6 (rapid) and 7 (blitz) list the players with a rating of that kind, and the standard list already carries those ratings.

## Czechia (ŠSČR)

| Item | Value |
|---|---|
| URL | [`https://elo.miramal.com/download/lok_sm_cz.xls`](https://elo.miramal.com/download/lok_sm_cz.xls), the national list (LOK) for Swiss Manager, linked from [chess.cz](https://www.chess.cz/sachovy-svaz-cr/elo/) |
| Verified | 2026-11-19, 200 |
| Size | 4.8 MB, 26,488 players; 14,648 with a national rating |
| Encoding | Old binary Excel (BIFF), code page 1250, one sheet |
| Updated | Monthly; the file is overwritten in place. Dated copies such as `20261101_lok_sm_cz.zip` sit beside it |
| Licence | None stated |

The header is `ID_no`, `Name`, `ClubName`, `BirthDay` (`00.00.YYYY`), `Sex`, `Rtg_nat`, `Rtg_int`, `Title`, `FIDE_no`, `Fed`, `ClubNo`, `Status`, then three empty columns. `Rtg_nat` is the national rating and `Rtg_int` FIDE's. Names are written `Surname Given`, without a comma.

## Colombia (FCA)

| Item | Value |
|---|---|
| URL | The [Elo page](https://federacioncolombianadeajedrez.com/elo-2/) links to the month's CSV, such as `https://federacioncolombianadeajedrez.com/wp-content/uploads/documentos-fca/ELO/EloNov.csv`. The name changes each month (`ELOOct.csv`, `EloNov.csv`), so Bragd reads the page and takes the first `.csv` link under `/ELO/` |
| Verified | 2026-11-19, 200 (page and file) |
| Size | 2.1 MB, 27,098 players |
| Encoding | Comma-separated, a header, CR LF; Latin-1 where a name has accents |
| Updated | Monthly |
| Licence | None stated. The site's `robots.txt` shuts out only its admin pages |

The header is `ID`, `FIDE`, `NOMBRE` (`Surname Surname, Given`), `LIGA` (the regional league), `NACIONAL`, `TITULO`, `STD`, `RAP`, `BLTZ`, `AI`, `Birthday` (`dd/mm/yyyy`), `Sex`. `NACIONAL` is the national rating; `STD`, `RAP` and `BLTZ` are FIDE's. Players with no FIDE ID have their own ID and an empty `FIDE`.

## Netherlands (KNSB)

| Item | Value |
|---|---|
| URL | [`https://www.schaakbond.nl/files/KLASSIEK.zip`](https://www.schaakbond.nl/files/KLASSIEK.zip), from the [download page](https://schaakbond.nl/rating/downloadlijsten/). `RAPID.zip` and `SNEL.zip` sit beside it |
| Verified | 2026-12-22, 200 |
| Size | 289 KB zipped, 812 KB unzipped, 19,394 players, 11,185 of them rated |
| Encoding | One CSV in the zip, named for the month (`2026-12 klassiek.csv`). Windows-1252, CR LF, `;`-separated, each line ending in a `;` |
| Updated | Monthly (last changed 1 Dec 2026) |
| Licence | None stated. The download page says: "De actuele ratinglijsten zijn altijd beschikbaar via dezelfde downloadlinks. Softwareprogramma's kunnen hierdoor automatisch de nieuwste lijsten ophalen." (The current lists are always at the same links, so software can fetch the newest lists automatically.) |

The header is `Relatienummer` (KNSB number), `Naam` (`Surname, Given`, a prefix such as `'t` kept in front), `Titel` (FIDE title), `FED`, `Rating` (empty for none), `Nv` (games, capped at 100), `Geboren` (birth year), `S` (`w` for women). There is no FIDE ID. Bragd fetches all three lists, classical, rapid (`RAPID.zip`, 278 KB) and blitz (`SNEL.zip`, 257 KB), written the same way, and joins them by `Relatienummer`: each player has their KNSB standard, rapid and blitz ratings, and one on only the rapid or blitz list comes in too. A fetch that misses one of the three fails and keeps last month's players.

## Japan (JCA)

| Item | Value |
|---|---|
| URL | The [rating category's feed](https://japanchess.org/category/rating/feed/) lists the month's posts newest first, and the newest links the month's XLSX, such as `https://japanchess.org/wp-content/uploads/2026/11/2026-12-01.xlsx`. The name changes each month, so Bragd reads the feed and takes its first `.xlsx` link under `/wp-content/uploads/` |
| Verified | 2026-12-22, 200 (feed and file) |
| Size | 98 KB, 1,290 players, 696 with a standard rating |
| Encoding | XLSX. The first sheet explains the columns; the second, named for the date, is the list, under a row holding its date |
| Updated | Monthly |
| Licence | None stated. The site has only a privacy policy, and its `robots.txt` shuts out only its admin pages |

The header is `ID` (JCA ID, such as `N07920247`), `Name` (romaji, `Surname Given`), `Kanji`, `ST-K`, `ST`, `ST-G`, `RP-K`, `RP`, `RP-G`. `ST` is the standard rating and `RP` the rapid one, `0` for none; `-K` is the K-factor and `-G` the games this month. There is no FIDE ID or birth year.

## Greece (ΕΣΟ)

| Item | Value |
|---|---|
| URL | The [Elo category's feed](https://www.chessfed.gr/archives/category/elo/feed) lists the posts newest first, and the newest links the half year's list, such as `https://chessfed.gr/files/elo/ratings2026b.zip`. Bragd reads the feed and takes its first `.zip` link under `/files/elo/` |
| Verified | 2026-12-22, 200 (feed and file) |
| Size | 3.9 MB zipped, 15 MB unzipped, 64,553 players, 47,235 rated, 22,475 with a FIDE ID |
| Encoding | An old binary Excel file (BIFF, UTF-16) in the zip, made for Swiss Manager. The same file is also offered unzipped (`ratings2026b.xls`) |
| Updated | Twice a year (`2026a`, `2026b`) |
| Licence | None stated. The footer says "© 2026 ΕΛΛΗΝΙΚΗ ΣΚΑΚΙΣΤΙΚΗ ΟΜΟΣΠΟΝΔΙΑ"; there is a privacy policy only. `robots.txt` shuts out only the admin pages |

The header is `ID_No`, `Fide_No`, `Name` (Greek, `SURNAME, GIVEN`), `Fathername`, `Sex`, `Fed`, `Title_gr` (Greek categories), `Clubnumber`, `ClubName`, `Birthday` (`YYYY/MM/DD`), `Rtg_Nat`, `Games`, `Games_Rated`, `Rtg_Nat_Previous`, `Rtg_Change`, `Lastname_En`, `Fistname_En`, `Cz_Flag`. The Czech reader reads it: the same columns, their names in other case. Bragd keeps neither the father's name nor the sex.

## Lists Bragd does not fetch

Checked again on 2026-12-22. The Netherlands, Japan and Greece are now fetched. Nothing was asked of any federation; what each would need is below.

- **Germany (DSB):** the README in the zip says publishing the data needs prior agreement with the DWZ referee. Bragd waits for the DSB's agreement: the owner would ask the DSB's DWZ referee whether a desktop app may download the export and keep it on the user's machine for check-in, never republished.
- **Australia (ACF):** the terms forbid importing the files into any other database or program. The owner would ask the ACF's ratings officer for an exception for a local import of the master file.
- **Catalonia (FCE):** the legal notice allows private download but forbids transforming the content, which an import does. The owner would ask the FCE whether a free desktop app may load `EloActualStd.xls` on the user's machine.
- **Austria (ÖSB):** the [ÖSB page on chess-results.com](https://chess-results.com/OesbEloSuche.aspx) links to the current zip (`Eloliste_20261001.zip`, an old binary Excel file inside), so the address could be found each month. But the site's [Impressum](https://chess-results.com/Impressum.aspx?lan=1) says: "Eine Vervielfältigung oder Verwendung in anderen elektronischen oder gedruckten Publikationen ist ohne meine ausdrückliche Zustimmung nicht gestattet." (Copying or use in other electronic or printed publications needs express consent.) The ÖSB's own [Impressum](https://www.chess.at/schachbund/impressum.html) says the same of its content: "ohne ausdrückliche Zustimmung des Autors (OESB) nicht gestattet". On 2026-12-22 the page still offered the 1 October file. The owner would ask both the ÖSB and the operator of chess-results.com for express consent to fetch the zip each period and use it locally.
- **Armenia:** the download is a form post (`operation=international_xls_export`), with no address to fetch; the same address as a GET gives the page, not the file. No terms were found. The owner would ask the Chess Federation of Armenia for a plain address for the export.
- **Switzerland, Belgium, Norway, Poland, Estonia, Israel, Georgia, Latvia:** a search page or a JavaScript app only, with no file or documented API. Norway's ratings are behind a member login.
- **Lithuania, Chile, Peru, Mexico, South Korea, Iran:** no list found, or the federation's site was not found. `kcf.or.kr` and `fcf.ir`, named here before, are not chess sites.

## Other federations

"FIDE list only" means the federation's own site shows no download that a program can fetch. Where a row says "web page only", a person can look players up but the page has no file or API. "Verified" is the HTTP status of the file or page on 2026-11-01. Federations not listed individually in this table were not searched beyond their home page.

| Country | Federation | List | Format | Licence | Updated | Verified |
|---|---|---|---|---|---|---|
| Germany | DSB (DWZ) | [LV-0-csv.zip](https://www.schachbund.de/download-dwz-daten.html?file=files/wertungsportal/downloads/export/csv/LV-0-csv.zip), the whole DSB, 3.1 MB; one zip per regional association (`LV-1` to `LV-M`) is on the [download page](https://www.schachbund.de/download-dwz-daten.html) | ZIP of `spieler.csv`, `vereine.csv`, `verbaende.csv`, `README.txt`. Comma separated, Windows-1252. Fields: ID, club number, membership number, status (A active, P passive), "Surname,Given name", sex, birth year, last evaluation week, DWZ, index, FIDE rating, title, ID, country, rapid and blitz | The README says: "Eine Veröffentlichung dieser Daten ist nur nach vorheriger Absprache mit dem zuständigen DWZ-Referenten erlaubt!" (publishing needs prior agreement) | Every day at 04:15, DWZ joined with the current FIDE data. 97,712 players on 31 Oct 2026 | 200 (file), 200 (page) |
| England (UK) | ECF | [rating-list/csv](https://rating.englishchess.org.uk/api/rating-list/csv), 4.5 MB, 45,830 rows; also [json](https://rating.englishchess.org.uk/api/rating-list/json) and [sm](https://rating.englishchess.org.uk/api/rating-list/sm) (Swiss Manager, fewer columns) | CSV with a header: ECF code, name, member number, FIDE ID, sex, nation, original and revised standard, rapid and blitz (also online), club code, club name, title | None stated. The [API page](https://rating.englishchess.org.uk/help/api) says "Subject to change without notice currently" and limits use to 10 minutes of processing per day per class C network | "Original" ratings at month end, "revised" ratings nightly | 200 (csv); API page 200 |
| Australia | ACF | [rating-lists page](https://auschess.org.au/rating-lists/) with [sepmst26.txt](https://auschess.org.au/wp-content/uploads/2026/09/sepmst26.txt) (master file, 2.4 MB), [sep26act.txt](https://auschess.org.au/wp-content/uploads/2026/09/sep26act.txt) (active, 226 KB), `sep26quick.txt`, and Vega and Swiss Perfect zips ([vegamast.zip](https://auschess.org.au/wp-content/uploads/2026/09/vegamast.zip) 0.9 MB, [acfmast.zip](https://auschess.org.au/wp-content/uploads/2026/09/acfmast.zip) 1.4 MB) | Fixed-width TXT, CR LF: rating (with reliability mark), games, rank and points columns, state, name. Master file starts `ACF Master File for September 2026`; the first column is the ACF ID | Copyright ACF. The page says that by downloading you agree not to modify, extract or reverse engineer the data, or import it into other systems. Bragd must not import it | Per rating period; the page says "Updated September 5th, 2026". File names carry the month, so the URL changes | 200 (page); files 206 on a range request. A plain HEAD request returned 404 |
| Canada | CFC | Fetched: see [Canada (CFC)](#canada-cfc). Also [cfcmembers.mde](https://storage.googleapis.com/cfc-public/data/cfcmembers.mde) (9.2 MB, Microsoft Access) and [tdlist.txt](https://storage.googleapis.com/cfc-public/data/tdlist.txt) (5.3 MB), linked from the [organisers page](https://www.chess.ca/en/organizers/) | CSV | None stated | See its section | 200 |
| New Zealand | NZCF | Fetched: see [New Zealand (NZCF)](#new-zealand-nzcf). The XLSX files on the [ratings page](https://compete.newzealandchess.co.nz/new-zealand-ratings-list/) carry the period in their names | JSON | None stated | Four times a year | 200 |
| Czechia | Šachový svaz ČR (LOK) | Fetched: see [Czechia (ŠSČR)](#czechia-šsčr). [lok_sm_cz.xls](https://elo.miramal.com/download/lok_sm_cz.xls) (4.7 MB), overwritten each period; dated zips such as [20261001_lok_sm_cz.zip](https://elo.miramal.com/download/20261001_lok_sm_cz.zip) beside it. [chess.cz](https://www.chess.cz/sachovy-svaz-cr/elo/) links only here and to FIDE | Old binary Excel (BIFF, code page 1250), made for Swiss Manager. Columns: ID_no, Name, ClubName, BirthDay (`00.00.YYYY`), Sex, Rtg_nat, Rtg_int, Title, FIDE_no, Fed, ClubNo, Status | None stated | Classical list each 1 February, rapid each 1 November; the list shown is dated 1 Oct 2026 | 200 |
| Finland | Suomen Shakkiliitto (SShL) | Fetched: see [Finland (SShL)](#finland-sshl). The older [selolist.txt](http://www.shakki.net/tasaselo/selolist.txt) is fixed-width with no FIDE ID | CSV | None stated | See its section | 200 |
| Spain | FEDA | [Lista Elo FEDA Diciembre 2023](https://feda.org/feda2k16/wp-content/uploads/2023_12_FEDA.xlsx), 3.4 MB; index page [elo-feda](https://feda.org/feda2k16/elo-feda/) | XLSX, one per month. Older months are zips (`2022-04.zip`, 2.8 MB, with a lookup program) | None stated | Monthly until December 2023. The page has no newer list, and the 2024 and 2026 file names I tried returned 404 | 200 (December 2023 file); 404 for later months |
| Spain | FCE (Catalonia) | [EloActualStd.xls](https://escacs.cat/arxielo/EloActualStd.xls) and [EloActualRpd.xls](https://escacs.cat/arxielo/EloActualRpd.xls) (580 KB each), linked from [the Elo page](https://escacs.cat/index.php/component/fce?op=25) | Tab-separated text despite the name, Latin 1: FCE code, name, sex, K, Elo, title, category, club. No FIDE ID | The [legal notice](https://escacs.cat/index.php/avis-legal) allows download "pel seu us privat i sense cap finalitat comercial" and forbids "transformació, distribució ... qualsevol altre forma d'explotació" | Monthly (last changed 31 Oct 2026) | 200 |
| Spain | Basque federation | FIDE list only | Not searched in depth | | | |
| Austria | ÖSB | [chess-results.com/OesbEloSuche.aspx](https://chess-results.com/OesbEloSuche.aspx) offers the list as a zipped Excel file, e.g. [Eloliste_20261001.zip](https://chess-results.com/download/elolisten/Eloliste_20261001.zip) | Excel in a zip; the file name carries the date | None stated | Per rating period | 200 |
| Switzerland | SSB | [Spielersuche](https://swisschess.ch/de/sport/rating-spieler/spielersuche) | Web table only (columns Code, FIDE-ID, Name, Vorname, Liz., Elo, Kat., Sektion). No export | None stated | Not stated | 200 |
| Armenia | Chess Federation of Armenia | [players-ratings](https://www.chessfed.am/am/players-ratings/) | The "Download in .xlsx" buttons post a form (`operation=international_xls_export`); there is no address to fetch | None stated | International list "as of 01/10/2026" | 200 (page) |
| Israel | Israel Chess Federation | [RatingUpdateInfo](https://www.chess.org.il/Players/RatingUpdateInfo.aspx) | Paginated web table only (number, name, rating, change, games) | Site terms page exists; content not read | Update dated 01/10/2026 | 200 |
| France | FFE | FIDE list only | The home page links only to Elo Rapide and to chess-results pages. No download found | | | home page 200 |
| Belgium | FRBE / KBSB | no public list found | The site is a JavaScript app; no file link found | | | home page 200 |
| Netherlands | KNSB | Fetched: see [Netherlands (KNSB)](#netherlands-knsb). `RAPID.zip` and `SNEL.zip` on the [download page](https://schaakbond.nl/rating/downloadlijsten/) too | CSV in a zip | None stated; the page invites software to fetch the lists | Monthly | 200 |
| Sweden | SSF | Fetched: see [Sweden (SSF)](#sweden-ssf). Public API, [documented](https://member.schack.se/swagger-ui/index.html): `https://member.schack.se/public/api/v1/ratinglist/federation/date/{YYYY-MM-DD}/ratingtype/{1,6,7}/category/0` | JSON, UTF-8: SSF ID, names, birth year, FIDE ID, club, standard, rapid and blitz ratings | The [terms](https://halvarsson.no-ip.com/wordpressssf/publikt-api/anvandarvillkor/) allow use in other products, commercial use included, if the source is named. The date is part of the address; `2026-11-01` answered with 3,319 players, a date with no list answers `[]` | Monthly | 200 |
| Norway | NSF | no public list found | No rating page found on the home page | | | home page 200 |
| Poland | PZSzach | no public list found | The member and club registers are web pages; no ranking file | | | home page 200 |
| Estonia | Eesti Maleliit | no public list found | The site is a JavaScript app; no file link found | | | home page 200 |
| Greece | Hellenic Chess Federation (ΕΣΟ) | Fetched: see [Greece (ΕΣΟ)](#greece-εσο). [chessfed.gr/elo](https://www.chessfed.gr/elo) is a search page as well | Excel in a zip | None stated | Twice a year | 200 |
| Ukraine | UCF | no public list found | `ucf.org.ua` now redirects to an unrelated site; do not use | | | 200 but wrong site |
| Italy | FSI | no public list found | Not checked beyond the home page | | | home page 200 |
| Singapore | Singapore Chess Federation | FIDE list only | Not checked beyond the home page | | | home page 200 |
| Taiwan | Chinese Taipei Chess Association | FIDE list only | Not checked beyond the home page | | | home page 200 |
| Iran | Iran Chess Federation | no public list found | No federation site found. `fcf.ir`, named here before, is the Farabi Cinema Foundation; `chess.org.ir` does not resolve | | | wrong site |
| Argentina | FADA | FIDE list only | The address `fada.org.ar` I tried belongs to another sport; not confirmed | | | 200, wrong site |
| Japan | JCA | Fetched: see [Japan (JCA)](#japan-jca). A PDF of each month's list sits beside the XLSX | XLSX | None stated | Monthly | 200 |
| South Korea | Korea Chess Federation | no public list found | No federation site found. `kcf.or.kr`, named here before, is the Korea Code Fair | | | wrong site |
| Georgia | Georgian Chess Federation | no public list found | [geochess.ge](https://geochess.ge/) has rating pages but no download | | | 200 |
| Lithuania | LŠF | FIDE list only | `lsf.lt` belongs to another sport; `sachmatai.lt` is "under reconstruction" | | | wrong site |
| Latvia | LŠF | no public list found | [sahafederacija.lv](https://www.sahafederacija.lv/) is a JavaScript app | | | 200 |
| Mexico | FEMEXA | FIDE list only | Not reachable by the address tried | | | not reachable |
| Colombia | Federación Colombiana de Ajedrez | Fetched: see [Colombia (FCA)](#colombia-fca). The [Elo page](https://federacioncolombianadeajedrez.com/elo-2/) also links an XLSX (`Elo_Nac_COL_noviembre_2026.xlsx`) and a Swiss Manager file | CSV | None stated | Monthly | 200 |
| Chile, Peru | national federations | FIDE list only | Not reachable: `ajedrezchile.cl` now leads to an unrelated site; the Peruvian addresses tried do not resolve | | | not reachable |
| Bolivia, Costa Rica, Cuba, Dominican Republic, Ecuador, Guatemala, Honduras, Nicaragua, Panama, Puerto Rico, El Salvador, Uruguay, Venezuela | national federations | FIDE list only | Not searched; no national list known | | | not checked |

Data from the German, English, Canadian, Finnish, New Zealand, Australian, Danish, Colombian, Dutch, Japanese and Greek rows has names and birth years or member numbers of private people. Bragd keeps any list it downloads on the machine and does not upload it.

## Questions

#### Why is my federation's list missing?

Most small federations only use the FIDE list, and many of the others publish no file, only a search page. A search page is no use to Bragd, which must fetch a list on a schedule and check players offline. Where a federation has a list but its terms forbid use in other software (Australia, Catalonia) or ask for agreement first (Germany), the federation's permission is needed before Bragd can use it.

#### Is a downloaded list sent anywhere?

No. It stays in `rating-lists.sqlite` on your machine. Searching it at check-in asks nothing of the network.

#### How big are the downloads?

The FIDE combined list is 45 MB zipped and 320 MB unzipped, about 1.9 million lines. The standard-only list is 13 MB. The Danish list is 0.5 MB, the Finnish 0.75 MB, the New Zealand 0.9 MB, the Swedish 1 MB, the English 4.5 MB, the Czech 4.8 MB and the Canadian 5.4 MB; the Japanese list is 0.1 MB, the Dutch 0.3 MB, the Colombian 2.1 MB and the Greek 3.9 MB zipped. The wizard and the Sources page show each list's size before anything is downloaded. A download more than four times that size waits for your yes, as any download over its cap does, and a zipped list may unpack to at most twenty times it, so a host that serves something else cannot fill your disk.

#### How much disk does a list take, and how fast is a search?

The whole FIDE list, 1,949,163 players, takes 386 MB in `rating-lists.sqlite`, its name index included (measured on 2026-11-01). The import takes about a minute and a half. A search by name reads only the players whose names match, through the index: a full name such as `magnus carlsen` or a surname such as `nielsen` is answered at once. A single letter matches most of the list and takes longest.

#### How often does Bragd fetch?

Once a month, once you tick the list in the wizard or turn it on under Sources. FIDE builds its files on the last day of the month. **Fetch now** on the Sources page fetches one at once.

#### Can I use a list Bragd does not know?

Not yet. Bragd reads only the twelve lists above. Members a list does not have can be added to a Club by hand, with their IDs ([Clubs](../clubs/clubs.md)).

---
[← Previous: Privacy](privacy.md) · [Next: Reporting results →](reporting-results.md)
