<script>
  // A Club's Tournaments: set one up, then on the night register and check in players, pair,
  // show the pairings on a second screen, enter and correct results, and publish. Rust decides
  // every pairing, warning, tiebreak and export (bragd_clubs::tournament); this page draws it.
  import * as api from "./api.js";
  import { t, num, when, today } from "./i18n.svelte.js";
  import { ask } from "./confirm.js";
  import { tabKeys } from "./tabs.js";
  import Why from "./Why.svelte";
  import { here as place, set } from "./nav.svelte.js";
  import Scroll from "./Scroll.svelte";

  /** @type {{ club: any, by: number|null, role: string|null, onclub: (v: any) => void, onopen: (open: boolean) => void }} */
  let { club, by, role, onclub, onopen } = $props();

  /** The open Tournament's view. @type {any} */
  let tv = $state(null);
  /** The open Tournament and its tab are part of the place, so Back returns to them. */
  const tab = $derived(place.view.tournament_tab ?? "players");
  let error = $state("");
  let note = $state("");
  const blank = () => ({ name: "", system: "dutch", baku: false, standings: "percentage", best: 10, rounds: 7, date: today(), place: "", variant: variants[0]?.key ?? "chess", handicap: false, reduction: 0, max: 9, matchTo: 7 });
  /** The Variants of the Families turned on. @type {any[]} */
  let variants = $state([]);
  let fresh = $state(blank());
  api.tournamentVariants().then((v) => {
    variants = v;
    if (!v.some((x) => x.key === fresh.variant)) fresh.variant = v[0]?.key ?? "chess";
  });
  const family = $derived(variants.find((v) => v.key === fresh.variant)?.family);
  /** The guest being added: typed in, or found in a rating list. */
  let guest = $state({ name: "", rating: "", fide_id: "", national_id: "", federation: "", title: "" });
  let member = $state(/** @type {number|null} */ (null));
  let here = $state(true);
  let query = $state("");
  /** @type {any[]|null} */
  let found = $state(null);
  /** The pairing being changed by hand: boards as [white, black], the bye, the reason. @type {any} */
  let edit = $state(null);
  /** @type {string[]|null} */
  let warnings = $state(null);
  /** The tiebreak list being edited, by code. @type {string[]|null} */
  let order = $state(null);
  let adding = $state("");
  /** Guests pasted as a list, a line each. */
  let list = $state("");
  let guestName = $state(/** @type {HTMLInputElement|null} */ (null));
  /** @type {any} */
  let whyBox;
  /** What Rust says of the system picked for a new Tournament: its tiebreaks, and whether its Rounds are declared. @type {any} */
  let defaults = $state({ tiebreaks: [], declaresRounds: true });
  $effect(() => {
    api.tournamentDefaults(systemOf(fresh)).then((v) => (defaults = v));
  });
  // An open Tournament takes the page (Clubs folds the rest away).
  $effect(() => onopen(tv !== null));
  // Back (or a link) names the Tournament to show.
  $effect(() => {
    const id = place.view.tournament;
    if (id == null) tv = null;
    else if (tv?.id !== id) open(id);
  });
  const close = () => set({ tournament: null, tournament_tab: null });

  const official = $derived(by !== null && (role === "director" || role === "arbiter") && !club.held_by);
  const director = $derived(by !== null && role === "director" && !club.held_by);
  const T = $derived(tv?.tournament);
  const last = $derived(T && T.played.length ? T.played.length - 1 : -1);
  const name = (/** @type {number} */ p) => T.players[p]?.name ?? "";
  const registered = $derived(new Set(T ? T.players.map((/** @type {any} */ p) => p.member).filter((/** @type {any} */ m) => m !== null) : []));
  const free = $derived(club.members.filter((/** @type {any} */ m) => !registered.has(m.id)));
  /** The pairing systems as the picker offers them; Rust names and pairs each one. */
  const SYSTEMS = ["dutch", "monrad", "nordic", "drop_in", "round_robin", "double_round_robin", "knockout", "scheveningen", "double_scheveningen", "arena"];
  /** The picker's choice as the System Rust takes. */
  function systemOf(/** @type {any} */ f) {
    const double = f.system.startsWith("double_");
    if (f.system === "dutch") return { kind: "dutch", baku: f.baku };
    if (f.system === "drop_in") return { kind: "drop_in", standings: f.standings === "best" ? { best: Number(f.best) } : f.standings };
    if (f.system.endsWith("round_robin")) return { kind: "round_robin", double };
    if (f.system.endsWith("scheveningen")) return { kind: "scheveningen", double };
    return { kind: f.system };
  }
  const TABS = ["players", "round", "standings", "exports", "log"];

  const run = (/** @type {() => Promise<any>} */ f) => api.attempt(f, (e) => (error = e));
  /** Runs a change that gives the Tournament's view back. */
  const change = (/** @type {() => Promise<any>} */ f) => run(f).then((v) => v && (tv = v));

  async function open(/** @type {number} */ id) {
    const v = await run(() => api.tournamentView(id));
    if (v) {
      tv = v;
      if (place.view.tournament !== id) set({ tournament: id, tournament_tab: v.tournament.played.length ? "round" : "players" });
      edit = order = warnings = null;
    }
  }
  async function create(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const handicap = family === "go" && fresh.handicap ? { reduction: Number(fresh.reduction), max: Number(fresh.max) } : null;
    const matchTo = family === "backgammon" ? Number(fresh.matchTo) : null;
    const v = await run(() => api.tournamentNew(by, fresh.name, systemOf(fresh), Number(fresh.rounds), fresh.date, fresh.place, fresh.variant, handicap, matchTo));
    if (v) {
      onclub(v);
      fresh = blank();
      if (v.tournaments.length) open(v.tournaments[0].id);
    }
  }
  async function importBundle() {
    const v = await run(() => api.tournamentImport(by));
    if (v) onclub(v);
  }
  async function remove() {
    if (!(await ask(t("tournaments.remove_confirm", { name: T.name }), t("tournaments.remove")))) return;
    const v = await run(() => api.tournamentRemove(by, tv.id));
    if (v) {
      close();
      onclub(v);
    }
  }
  /** Deletes one the Club file holds damaged, which cannot be opened. */
  async function removeDamaged(/** @type {any} */ x) {
    if (!(await ask(t("tournaments.remove_confirm", { name: x.name || `#${x.id}` }), t("tournaments.remove")))) return;
    const v = await run(() => api.tournamentRemove(by, x.id));
    if (v) onclub(v);
  }

  async function addMember() {
    const m = club.members.find((/** @type {any} */ x) => x.id === member);
    if (!m) return;
    const player = { name: m.name, rating: Math.round(m.rating.rating), fide_id: m.fide_id, national_id: m.national_id, federation: m.federation, member: m.id };
    await change(() => api.tournamentRegister(by, tv.id, player, here));
    member = null;
  }
  async function addGuest(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const player = { name: guest.name, rating: Number(guest.rating) || 0, fide_id: guest.fide_id, national_id: guest.national_id, federation: guest.federation, title: guest.title };
    const v = await change(() => api.tournamentRegister(by, tv.id, player, here));
    if (v) {
      guest = { name: "", rating: "", fide_id: "", national_id: "", federation: "", title: "" };
      // The next guest is typed straight in: Enter adds, and Name has the focus again.
      guestName?.focus();
    }
  }
  async function addList() {
    const v = await change(() => api.tournamentRegisterList(by, tv.id, list, here));
    if (v) list = "";
  }
  async function search(/** @type {Event} */ e) {
    e.preventDefault();
    found = (await run(() => api.ratingSearch(query))) ?? [];
  }
  /** A player found in a rating list fills the guest form. */
  function use(/** @type {any} */ p) {
    const fide = p.fide;
    // A federation's list keeps its own ID, for the national rating records of the TRF.
    guest = { name: p.name, rating: p.rating ?? "", fide_id: fide ? p.id : p.fide_id || "", national_id: fide ? "" : p.id, federation: fide ? p.federation : "", title: p.title || "" };
    found = null;
  }

  async function setResult(/** @type {number} */ r, /** @type {number} */ b, /** @type {string} */ value) {
    const g = T.played[r].games[b];
    let why = "";
    if (g.result) {
      why = (await whyBox.ask(t("tournaments.why_correction"))) ?? "";
      if (!why) return change(() => api.tournamentView(tv.id));
    }
    await change(() => api.tournamentResult(by, tv.id, r, b, value || null, why));
  }
  async function setPlayoff(/** @type {number} */ r, /** @type {number} */ b, /** @type {string} */ value) {
    let why = "";
    if (T.played[r].games[b].playoff !== null) {
      why = (await whyBox.ask(t("tournaments.why_correction"))) ?? "";
      if (!why) return change(() => api.tournamentView(tv.id));
    }
    await change(() => api.tournamentPlayoff(by, tv.id, r, b, value === "" ? null : Number(value), why));
  }
  async function pairAgain() {
    const why = await whyBox.ask(t("tournaments.why_pair_again"));
    if (why) await change(() => api.tournamentPairAgain(by, tv.id, why));
  }
  function startEdit() {
    const r = T.played[last];
    edit = { boards: r.games.map((/** @type {any} */ g) => [g.white, g.black]), bye: r.bye, why: "" };
    warnings = null;
  }
  const pairs = () => edit.boards.filter((/** @type {any} */ b) => b[0] !== null && b[1] !== null);
  async function check() {
    warnings = (await run(() => api.tournamentCheck(tv.id, pairs(), edit.bye))) ?? null;
  }
  async function keep(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const v = await change(() => api.tournamentSetPairing(by, tv.id, pairs(), edit.bye, edit.why));
    if (v) edit = warnings = null;
  }
  async function exportAs(/** @type {string} */ kind) {
    const p = await run(() => api.tournamentExport(tv.id, kind));
    note = p ? t("tournaments.saved", { path: p }) : "";
  }
  async function rate() {
    const v = await run(() => api.tournamentRate(by, tv.id));
    if (v) {
      onclub(v);
      await open(tv.id);
      note = t("tournaments.rated");
    }
  }
  function move(/** @type {number} */ i, /** @type {number} */ d) {
    if (!order) return;
    const o = [...order];
    [o[i], o[i + d]] = [o[i + d], o[i]];
    order = o;
  }
  const tbName = (/** @type {string} */ code) => tv.all.find((/** @type {any} */ x) => x.code === code)?.name ?? code;

  // Run online: the Bragd server's Clubs the user is in, and the form to hand the Tournament over.
  /** @type {any} */
  let online = $state(null);
  /** @type {any[]|null} */
  let serverClubs = $state(null);
  async function runOnline() {
    const v = await run(() => api.friendsView());
    // A moderator may also run an arena open to anyone signed in, of no Club.
    const clubs = [...(v?.signedIn && v.moderator && T.system.kind === "arena" ? [{ id: "open", name: t("online_tournaments.open_arena") }] : []), ...(v?.signedIn ? v.clubs : [])];
    serverClubs = clubs;
    // An arena starts at the next full hour unless the director says otherwise.
    const next = new Date(Date.now() + 3600000);
    next.setMinutes(0, 0, 0);
    const local = new Date(next.getTime() - next.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    online = { club: clubs[0]?.id ?? "", minutes: T.system.kind === "arena" ? 3 : 15, increment: T.system.kind === "arena" ? 2 : 5, rated: false, inLoop: false, loopMinutes: 5, absentMinutes: 5, arenaMinutes: 60, startsAt: local, minRating: "", maxRating: "", minGames: 0 };
  }
  async function handOver(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const o = online;
    if (by === null) return;
    const arena = T.system.kind === "arena";
    const openArena = arena && o.club === "open";
    const limit = (/** @type {any} */ x) => (openArena && x !== "" && x != null ? Number(x) : null);
    const id = await run(() =>
      api.otCreate({
        by,
        id: tv.id,
        club: openArena ? "" : o.club,
        minutes: Number(o.minutes),
        increment: Number(o.increment),
        rated: o.rated,
        inLoop: arena ? false : o.inLoop,
        loopMinutes: Number(o.loopMinutes),
        absentMinutes: Number(o.absentMinutes),
        arenaMinutes: arena ? Number(o.arenaMinutes) : null,
        // The local time picked, in seconds since 1970.
        startsAt: arena ? Math.floor(new Date(o.startsAt).getTime() / 1000) : null,
        open: openArena,
        minRating: limit(o.minRating),
        maxRating: limit(o.maxRating),
        minGames: limit(o.minGames),
      }),
    );
    if (id) {
      online = null;
      note = t("online_tournaments.handed_over");
      await open(tv.id);
    }
  }
  // An online Tournament's results come home while it is open here: each members' Game rates them at once.
  async function bringHome(/** @type {boolean} */ quiet) {
    if (by === null) return;
    const n = quiet ? await api.otBringHome(by, tv.id).catch(() => null) : await run(() => api.otBringHome(by, tv.id));
    if (n === null || n === undefined) return;
    if (!quiet || n > 0) note = t("online_tournaments.brought_home", { n: num(n) });
    const v = await api.tournamentView(tv.id).catch(() => null);
    if (v && tv?.id === v.id) tv = v;
  }
  $effect(() => {
    if (!T?.online || !director) return;
    const timer = setInterval(() => bringHome(true), 10000);
    return () => clearInterval(timer);
  });
</script>

{#snippet boards(/** @type {number} */ r, /** @type {string} */ by)}
  {@const round = T.played[r]}
  <Scroll {by}>
    <table>
      <thead>
        <tr><th>{t("tournaments.board")}</th><th>{t("tournaments.white")}</th><th>{t("tournaments.result")}</th><th>{t("tournaments.black")}</th></tr>
      </thead>
      <tbody>
        {#each round.games as g, b (b)}
          <tr>
            <td class="num">{b + 1}</td>
            <td>{name(g.white)}{#if g.handicap}<span class="dim"> · {g.handicap === 1 ? t("tournaments.handicap_one") : t("tournaments.handicap_n", { n: num(g.handicap) })}</span>{/if}</td>
            <td>
              <select data-walk="tournaments-result" aria-label={t("tournaments.result_of", { white: name(g.white), black: name(g.black) })} value={g.result ?? ""} disabled={!official} onchange={(e) => setResult(r, b, e.currentTarget.value)}>
                <option value="">–</option>
                {#each tv.outcomes as o}<option value={o}>{t(`tournaments.outcome.${o}`)}</option>{/each}
              </select>
              {#if T.system.kind === "knockout" && (g.result === "draw" || g.result === "double_forfeit")}
                <select aria-label={t("tournaments.playoff_of", { white: name(g.white), black: name(g.black) })} value={g.playoff ?? ""} disabled={!official} onchange={(e) => setPlayoff(r, b, e.currentTarget.value)}>
                  <option value="">{t("tournaments.playoff")}</option>
                  {#each [g.white, g.black] as p}<option value={p}>{name(p)}</option>{/each}
                </select>
              {/if}
            </td>
            <td>{name(g.black)}</td>
          </tr>
        {/each}
        {#if round.bye !== null}<tr><td></td><td colspan="3">{t("tournaments.has_bye", { name: name(round.bye) })}</td></tr>{/if}
        {#each round.half as p}<tr><td></td><td colspan="3">{t("tournaments.has_half_bye", { name: name(p) })}</td></tr>{/each}
        {#each tv.through[r] ?? [] as p}<tr><td></td><td colspan="3">{t("tournaments.through_bye", { name: name(p) })}</td></tr>{/each}
      </tbody>
    </table>
  </Scroll>
{/snippet}

<div class="panel">
  <Why bind:this={whyBox} />
  <h3>{t("tournaments.title")}</h3>
  {#if !tv}
    {#if club.tournaments.length === 0}<p class="dim">{t("tournaments.none_yet")}</p>{/if}
    <ul class="known">
      {#each club.tournaments as x (x.id)}
        <li>
          {#if x.damaged}
            <span>{x.name || `#${x.id}`}</span>
            <span class="error">{x.damaged}</span>
            <button disabled={!director} onclick={() => removeDamaged(x)}>{t("tournaments.remove")}</button>
          {:else}
            <button class="link" onclick={() => open(x.id)}>{x.name}</button>
            <span class="dim">{[x.date, x.system_name, t("tournaments.progress", { paired: num(x.paired), rounds: num(x.rounds), players: num(x.players) })].filter(Boolean).join(" · ")}</span>
          {/if}
        </li>
      {/each}
    </ul>
    <form onsubmit={create}>
      <h4>{t("tournaments.new")}</h4>
      <div class="grid">
        <label>{t("tournaments.name")} <input type="text" required bind:value={fresh.name} /></label>
        <label
          >{t("tournaments.system")}
          <select bind:value={fresh.system} aria-describedby="t-system-hint">
            {#each SYSTEMS as id}<option value={id}>{t(`tournaments.system.${id}`)}</option>{/each}
          </select>
        </label>
        <p class="dim wide" id="t-system-hint">{t(`tournaments.system.${fresh.system}.hint`)}</p>
        {#if defaults.declaresRounds}<label>{t("tournaments.rounds")} <input type="number" min="1" max="99" required bind:value={fresh.rounds} /></label>{/if}
        {#if fresh.system === "drop_in"}
          <label
            >{t("tournaments.standings_by")}
            <select bind:value={fresh.standings}>
              {#each ["percentage", "total", "best"] as by}<option value={by}>{t(`tournaments.standings_by.${by}`)}</option>{/each}
            </select>
          </label>
          {#if fresh.standings === "best"}<label>{t("tournaments.best_n")} <input type="number" min="1" max="99" required bind:value={fresh.best} /></label>{/if}
        {/if}
        <label>{t("tournaments.date")} <input type="date" bind:value={fresh.date} /></label>
        <label>{t("tournaments.place")} <input type="text" bind:value={fresh.place} /></label>
        {#if variants.length > 1}
          <label
            >{t("tournaments.variant")}
            <select bind:value={fresh.variant}>
              {#each variants as v (v.key)}<option value={v.key}>{v.name}</option>{/each}
            </select>
          </label>
        {/if}
        {#if family === "backgammon"}<label>{t("tournaments.match_to")} <input type="number" min="1" max="99" required bind:value={fresh.matchTo} /></label>{/if}
      </div>
      {#if fresh.system === "dutch"}<label class="check"><input type="checkbox" bind:checked={fresh.baku} /> {t("tournaments.baku")}</label>{/if}
      {#if family === "go"}
        <label class="check"><input type="checkbox" bind:checked={fresh.handicap} /> {t("tournaments.handicap")}</label>
        {#if fresh.handicap}
          <div class="grid">
            <label>{t("tournaments.handicap_reduction")} <input type="number" min="0" max="9" bind:value={fresh.reduction} /></label>
            <label>{t("tournaments.handicap_max")} <input type="number" min="0" max="9" bind:value={fresh.max} /></label>
          </div>
        {/if}
      {/if}
      <p class="dim">{t("tournaments.new_hint")}</p>
      {#if defaults.tiebreaks.length}<p class="dim">{t("tournaments.new_tiebreaks", { list: defaults.tiebreaks.map((/** @type {any} */ x) => x.name).join(", ") })}</p>{/if}
      <div class="row">
        <button class="primary" data-walk="tournaments-create" disabled={!official}>{t("tournaments.create")}</button>
        <button type="button" disabled={!official} onclick={importBundle}>{t("tournaments.import")}</button>
      </div>
    </form>
  {:else}
    <div class="head">
      <div>
        <h4>{T.name}</h4>
        <p class="dim">{[T.date, T.place, T.variant === "chess" ? "" : tv.variant, T.match_to ? t("tournaments.match_of", { points: num(T.match_to) }) : "", tv.system, t("tournaments.progress", { paired: num(T.played.length), rounds: num(T.rounds), players: num(T.players.length) })].filter(Boolean).join(" · ")}</p>
      </div>
      <div class="row">
        <button onclick={close}>{t("clubs.back", { name: club.name })}</button>
        <button disabled={!director} onclick={remove}>{t("tournaments.remove")}</button>
      </div>
    </div>
    {#if T.online}
      <div class="row online">
        <p class="dim">{t("online_tournaments.is_online")}</p>
        <button disabled={!director} onclick={() => bringHome(false)}>{t("online_tournaments.bring_home")}</button>
      </div>
    {:else if !T.played.length && director}
      {#if !online}
        <div class="row"><button onclick={runOnline}>{t("online_tournaments.run_online")}</button></div>
      {:else}
        <form class="online" onsubmit={handOver}>
          <h5>{t("online_tournaments.run_online")}</h5>
          <p class="dim">{t("online_tournaments.run_online_hint")}</p>
          {#if !serverClubs?.length}
            <p class="dim">{t("online_tournaments.no_server_club")}</p>
          {:else}
            <div class="grid">
              <label>{t("online_tournaments.server_club")} <select bind:value={online.club}>{#each serverClubs as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select></label>
              <label>{t("online_tournaments.minutes")} <input type="number" min="1" max="180" required bind:value={online.minutes} /></label>
              <label>{t("online_tournaments.increment")} <input type="number" min="0" max="180" required bind:value={online.increment} /></label>
              <label>{t("online_tournaments.absent_minutes")} <input type="number" min="1" max="60" required bind:value={online.absentMinutes} /></label>
              {#if T.system.kind === "arena"}
                <label>{t("online_tournaments.arena.starts_at")} <input type="datetime-local" required bind:value={online.startsAt} /></label>
                <label>{t("online_tournaments.arena.length")} <input type="number" min="30" max="180" required bind:value={online.arenaMinutes} /></label>
              {/if}
              {#if online.club === "open"}
                <label>{t("online_tournaments.min_rating")} <input type="number" min="0" max="4000" bind:value={online.minRating} /></label>
                <label>{t("online_tournaments.max_rating")} <input type="number" min="0" max="4000" bind:value={online.maxRating} /></label>
                <label>{t("online_tournaments.min_games")} <input type="number" min="0" max="1000" bind:value={online.minGames} /></label>
              {/if}
            </div>
            {#if online.club === "open"}<p class="dim">{t("online_tournaments.open_hint")}</p>{/if}
            <label class="check"><input type="checkbox" bind:checked={online.rated} /> {t("online_tournaments.rated")}</label>
            {#if T.system.kind !== "arena"}<label class="check"><input type="checkbox" bind:checked={online.inLoop} /> {t("online_tournaments.in_loop")}</label>{/if}
            {#if online.inLoop && T.system.kind !== "arena"}
              <p class="dim">{t("online_tournaments.in_loop_hint")}</p>
              <label>{t("online_tournaments.loop_minutes")} <input type="number" min="1" max="1440" required bind:value={online.loopMinutes} /></label>
            {/if}
          {/if}
          <div class="row">
            <button class="primary" disabled={!serverClubs?.length || !online.club}>{t("online_tournaments.hand_over")}</button>
            <button type="button" onclick={() => (online = null)}>{t("common.cancel")}</button>
          </div>
        </form>
      {/if}
    {/if}
    <div class="tabs" role="tablist" tabindex="-1" onkeydown={tabKeys}>
      {#each TABS as id}
        <button role="tab" id="tn-tab-{id}" data-walk="tn-tab-{id}" aria-controls="tn-panel" aria-selected={tab === id} tabindex={tab === id ? 0 : -1} class:current={tab === id} onclick={() => (set({ tournament_tab: id }), (error = note = ""))}>{t(`tournaments.tab.${id}`)}</button>
      {/each}
    </div>

    <div role="tabpanel" id="tn-panel" aria-labelledby="tn-tab-{tab}">
    {#if tab === "players"}
      <p class="dim">{t("tournaments.players_hint")}</p>
      {#if T.players.length}
        <div class="row">
          <button disabled={!official || !T.players.some((/** @type {any} */ p) => p.status === "away")} onclick={() => change(() => api.tournamentCheckInAll(by, tv.id))}>{t("tournaments.check_in_all")}</button>
        </div>
        <Scroll by="tn-tab-players">
          <table class="stack">
            <thead>
              <tr>
                <th>{t("tournaments.player")}</th><th>{t("clubs.rating")}</th>{#if T.system.kind === "scheveningen"}<th>{t("tournaments.team")}</th>{/if}<th>{t("tournaments.points")}</th><th>{t("tournaments.status")}</th>
              </tr>
            </thead>
            <tbody>
              {#each T.players as p, i (i)}
                <tr>
                  <td>{p.title ? `${p.title} ` : ""}{p.name}</td>
                  <td class="num" data-label={t("clubs.rating")}>{p.rating ? num(p.rating) : "–"}</td>
                  {#if T.system.kind === "scheveningen"}
                    <td data-label={t("tournaments.team")}>
                      <select aria-label={t("tournaments.team_of", { name: p.name })} value={p.team} disabled={!official || T.played.length > 0} onchange={(e) => change(() => api.tournamentTeam(by, tv.id, i, Number(e.currentTarget.value)))}>
                        <option value={0}>–</option>
                        {#each [1, 2] as n}<option value={n}>{t("tournaments.team_n", { n })}</option>{/each}
                      </select>
                    </td>
                  {/if}
                  <td class="num" data-label={t("tournaments.points")}>{tv.points[i]}</td>
                  <td>
                    <select aria-label={t("tournaments.status_of", { name: p.name })} value={p.status} disabled={!official} onchange={(e) => change(() => api.tournamentStatus(by, tv.id, i, e.currentTarget.value))}>
                      {#each tv.statuses as s}<option value={s}>{t(`tournaments.status.${s}`)}</option>{/each}
                    </select>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </Scroll>
      {/if}
      <h4>{t("tournaments.register")}</h4>
      <label class="check"><input type="checkbox" bind:checked={here} /> {t("tournaments.register_here")}</label>
      <div class="row">
        <label for="t-member">{t("tournaments.member")}</label>
        <select id="t-member" bind:value={member} disabled={!official || free.length === 0}>
          <option value={null}>–</option>
          {#each free as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
        </select>
        <button data-walk="tournaments-add" disabled={!official || member === null} onclick={addMember}>{t("tournaments.add")}</button>
      </div>
      <form onsubmit={addGuest}>
        <div class="row">
          <label for="t-find">{t("tournaments.guest")}</label>
          <input id="t-find" type="search" bind:value={query} placeholder={t("clubs.find_hint")} onkeydown={(e) => e.key === "Enter" && search(e)} />
          <button type="button" onclick={search}>{t("clubs.search")}</button>
        </div>
        {#if found}
          {#if found.length === 0}<p class="dim">{t("clubs.none_found")}</p>{/if}
          <ul class="known">
            {#each found as p (p.list + p.id)}
              <li>
                <button type="button" class="link" onclick={() => use(p)}>{p.name}</button>
                <span class="dim">{p.list} {p.id}{p.federation ? ` · ${p.federation}` : ""}{p.rating ? ` · ${num(p.rating)}` : ""}{p.rapid ? ` · ${t("strip.speed.rapid")} ${num(p.rapid)}` : ""}{p.blitz ? ` · ${t("strip.speed.blitz")} ${num(p.blitz)}` : ""}</span>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="grid">
          <label>{t("clubs.name")} <input type="text" required bind:this={guestName} bind:value={guest.name} /></label>
          <label>{t("clubs.rating")} <input type="number" min="0" max="4000" bind:value={guest.rating} /></label>
          <label>{t("clubs.fide_id")} <input type="text" inputmode="numeric" bind:value={guest.fide_id} /></label>
          <label>{t("clubs.federation")} <input type="text" maxlength="3" bind:value={guest.federation} /></label>
        </div>
        <button class="primary" disabled={!official}>{t("tournaments.add_guest")}</button>
        <p class="dim">{t("tournaments.add_guest_hint")}</p>
      </form>
      <details>
        <summary>{t("tournaments.paste")}</summary>
        <label>{t("tournaments.paste_label")} <textarea rows="6" bind:value={list}></textarea></label>
        <button disabled={!official || !list.trim()} onclick={addList}>{t("tournaments.paste_add")}</button>
      </details>
    {:else if tab === "round"}
      <div class="row">
        <button class="primary" data-walk="tournaments-pair" disabled={!official || !!tv.blocked} onclick={() => change(() => api.tournamentPair(by, tv.id))}>{t("tournaments.pair", { n: T.played.length + 1 })}</button>
        {#if tv.blocked}<span class="dim">{tv.blocked}</span>{/if}
      </div>
      {#if last >= 0}
        <h4 id="tn-round-last">{t("tournaments.round_n", { n: last + 1 })}</h4>
        {@render boards(last, "tn-round-last")}
        <div class="row">
          <button onclick={() => run(() => api.tournamentShow(tv.id, last))}>{t("tournaments.show")}</button>
          <button disabled={!director || T.played[last].games.some((/** @type {any} */ g) => g.result)} onclick={startEdit}>{t("tournaments.change_pairing")}</button>
          <button disabled={!official || T.played[last].games.some((/** @type {any} */ g) => g.result)} onclick={pairAgain}>{t("tournaments.pair_again")}</button>
        </div>
        <p class="dim">{t("tournaments.show_hint")}</p>
        {#if edit}
          <form class="edit" onsubmit={keep}>
            <h4>{t("tournaments.change_pairing")}</h4>
            <table class="pick">
              <thead>
                <tr><th>{t("tournaments.board")}</th><th>{t("tournaments.white")}</th><th>{t("tournaments.black")}</th></tr>
              </thead>
              <tbody>
                {#each edit.boards as b, i (i)}
                  <tr>
                    <td class="num">{i + 1}</td>
                    <td>
                      <select aria-label={t("tournaments.white_on", { n: i + 1 })} bind:value={b[0]} onchange={() => (warnings = null)}>
                        <option value={null}>–</option>
                        {#each T.players as p, k (k)}{#if p.status !== "withdrawn"}<option value={k}>{p.name}</option>{/if}{/each}
                      </select>
                    </td>
                    <td>
                      <select aria-label={t("tournaments.black_on", { n: i + 1 })} bind:value={b[1]} onchange={() => (warnings = null)}>
                        <option value={null}>–</option>
                        {#each T.players as p, k (k)}{#if p.status !== "withdrawn"}<option value={k}>{p.name}</option>{/if}{/each}
                      </select>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <div class="row">
              <button type="button" onclick={() => (edit.boards = [...edit.boards, [null, null]])}>{t("tournaments.add_board")}</button>
              <label for="t-bye">{t("tournaments.bye_label")}</label>
              <select id="t-bye" bind:value={edit.bye} onchange={() => (warnings = null)}>
                <option value={null}>–</option>
                {#each T.players as p, k (k)}{#if p.status !== "withdrawn"}<option value={k}>{p.name}</option>{/if}{/each}
              </select>
            </div>
            <button type="button" onclick={check}>{t("tournaments.check")}</button>
            {#if warnings}
              {#if warnings.length === 0}<p class="ok" role="status">{t("tournaments.no_warnings")}</p>{/if}
              <ul class="warnings" role="status">
                {#each warnings as w}<li>{w}</li>{/each}
              </ul>
            {/if}
            <label>{t("clubs.why")} <input type="text" required bind:value={edit.why} placeholder={t("tournaments.why_pairing_hint")} /></label>
            <div class="row">
              <button class="primary" disabled={warnings === null}>{t("tournaments.keep_pairing")}</button>
              <button type="button" onclick={() => (edit = warnings = null)}>{t("clubs.cancel")}</button>
            </div>
            {#if warnings === null}<p class="dim">{t("tournaments.check_first")}</p>{/if}
          </form>
        {/if}
        {#each T.played.slice(0, last) as _, r (r)}
          <details>
            <summary id="tn-round-{r}">{t("tournaments.round_n", { n: r + 1 })}</summary>
            {@render boards(r, `tn-round-${r}`)}
          </details>
        {/each}
      {/if}
    {:else if tab === "standings"}
      <Scroll by="tn-tab-standings">
        <table class="stack">
          <thead>
            <tr>
              <th>{t("tournaments.rank")}</th><th>{t("tournaments.player")}</th><th>{t("tournaments.points")}</th>
              {#each tv.tiebreaks as tb}<th><abbr title={tb.name}>{tb.code}</abbr></th>{/each}
            </tr>
          </thead>
          <tbody>
            {#each tv.standings as s (s.player)}
              <tr>
                <td class="num">{s.rank}</td>
                <td>{name(s.player)}</td>
                <td class="num" data-label={t("tournaments.points")}>{s.points}</td>
                {#each s.tiebreaks as v, k}<td class="num" data-label={tv.tiebreaks[k].code}>{v}</td>{/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </Scroll>
      {#if tv.teams.length}
        <h4 id="tn-team-score">{t("tournaments.team_score")}</h4>
        <Scroll by="tn-team-score">
          <table>
            <thead>
              <tr><th></th>{#each [1, 2] as n}<th>{t("tournaments.team_n", { n })}</th>{/each}</tr>
            </thead>
            <tbody>
              {#each tv.teams as s, r (r)}
                <tr class:total={r === tv.teams.length - 1}>
                  <td>{r === tv.teams.length - 1 ? t("tournaments.total") : t("tournaments.round_n", { n: r + 1 })}</td>
                  {#each [0, 1] as k}<td class="num">{s.boards[k]} ({num(s.matches[k])})</td>{/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </Scroll>
        <p class="dim">{t("tournaments.team_score_hint")}</p>
      {/if}
      <!-- A knockout ranks by how far a player went: it has no tiebreaks to order. -->
      {#if T.system.kind !== "knockout"}
      <h4>{t("tournaments.tiebreaks")}</h4>
      <p class="dim">{t("tournaments.tiebreaks_hint")}</p>
      {#if order}
        <ol class="order">
          {#each order as code, i (code)}
            <li>
              <span>{tbName(code)} <span class="dim">({code})</span></span>
              <button disabled={i === 0} aria-label={t("tournaments.up", { name: tbName(code) })} onclick={() => move(i, -1)}>↑</button>
              <button disabled={i === order.length - 1} aria-label={t("tournaments.down", { name: tbName(code) })} onclick={() => move(i, 1)}>↓</button>
              <button aria-label={t("tournaments.drop", { name: tbName(code) })} onclick={() => order && (order = order.filter((c) => c !== code))}>✕</button>
            </li>
          {/each}
        </ol>
        <div class="row">
          <select aria-label={t("tournaments.add_tiebreak")} bind:value={adding}>
            <option value="">–</option>
            {#each tv.all.filter((/** @type {any} */ x) => !order?.includes(x.code)) as x (x.code)}<option value={x.code}>{x.name} ({x.code})</option>{/each}
          </select>
          <button disabled={!adding} onclick={() => order && ((order = [...order, adding]), (adding = ""))}>{t("tournaments.add")}</button>
        </div>
        <div class="row">
          <button class="primary" onclick={() => change(() => api.tournamentTiebreaks(by, tv.id, order ?? [])).then((v) => v && (order = null))}>{t("clubs.save")}</button>
          <button onclick={() => (order = null)}>{t("clubs.cancel")}</button>
        </div>
      {:else}
        <ol class="order">
          {#each tv.tiebreaks as tb}<li>{tb.name} <span class="dim">({tb.code})</span></li>{/each}
        </ol>
        <button disabled={!official} onclick={() => (order = tv.tiebreaks.map((/** @type {any} */ x) => x.code))}>{t("tournaments.change_tiebreaks")}</button>
      {/if}
      {/if}
      <h4>{t("tournaments.rate")}</h4>
      <p class="dim">{T.rated ? t("tournaments.rated") : t("tournaments.rate_hint")}</p>
      {#if !T.rated && !tv.over}<p class="dim">{t("tournaments.error.not_over")}</p>{/if}
      <button disabled={!director || T.rated || !tv.over} onclick={rate}>{t("tournaments.rate_button")}</button>
    {:else if tab === "exports"}
      <p class="dim">{t("tournaments.exports_hint")}</p>
      <ul class="exports">
        {#each ["html", "trf", "pgn", "bundle"] as kind}
          <li>
            <button onclick={() => exportAs(kind)}>{t(`tournaments.export.${kind}`)}</button>
            <span class="dim">{t(`tournaments.export.${kind}.hint`)}</span>
          </li>
        {/each}
      </ul>
      {#if variants.find((v) => v.key === T.variant)?.family === "chess"}<p class="dim">{t("tournaments.dsu")}</p>{/if}
    {:else}
      {#if T.log.length === 0}
        <p class="dim">{t("clubs.log_empty")}</p>
      {:else}
        <Scroll by="tn-tab-log">
          <table class="stack">
            <thead>
              <tr><th>{t("clubs.when")}</th><th>{t("clubs.who")}</th><th>{t("tournaments.concerns")}</th><th>{t("clubs.change")}</th><th>{t("clubs.why")}</th></tr>
            </thead>
            <tbody>
              {#each [...T.log].reverse() as e, i (i)}
                <tr>
                  <td>{when(e.at)}</td>
                  <td>{e.who}</td>
                  <td>{e.member}</td>
                  <td>{t(`tournaments.log.${e.what}`)}: {e.what === "status" ? `${t(`tournaments.status.${e.old}`)} → ${t(`tournaments.status.${e.new}`)}` : `${e.old} → ${e.new}`}</td>
                  <td data-label={t("clubs.why")}>{e.why}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </Scroll>
      {/if}
    {/if}
    </div>
  {/if}
  {#if note}<p class="dim" role="status">{note}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  h3,
  h4 {
    font-size: 1.05rem;
    margin: 0.6rem 0 0.4rem;
  }
  p {
    margin: 0.3rem 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: start;
    flex-wrap: wrap;
    gap: 0.6rem;
  }
  .row {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
    align-items: center;
    margin: 0.3rem 0;
  }
  form.online {
    border-left: 3px solid var(--accent);
    padding-left: 0.6rem;
    margin: 0.4rem 0;
  }
  h5 {
    font-size: 0.95rem;
    margin: 0.3rem 0;
  }
  .row input[type="search"] {
    flex: 1;
    min-width: 10rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
    gap: 0.5rem;
    margin-bottom: 0.5rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .row label,
  label.check {
    display: inline-flex;
    flex-direction: row;
    align-items: center;
    gap: 0.3rem;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    border-bottom: 1px solid var(--border);
    padding-bottom: 0.4rem;
    margin: 0.4rem 0;
  }
  .tabs button.current {
    background: var(--sel-bg);
    color: var(--sel-fg);
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  th,
  td {
    text-align: start;
    padding: 0.25rem 0.5rem;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }
  tr.total td {
    font-weight: 600;
  }
  .num {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .known,
  .exports {
    list-style: none;
    padding: 0;
    margin: 0.3rem 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .known li,
  .exports li {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: baseline;
  }
  .order li {
    display: flex;
    gap: 0.3rem;
    align-items: center;
    margin: 0.15rem 0;
  }
  .order li > span:first-child {
    flex: 1;
  }
  .edit {
    border-top: 1px solid var(--border);
    margin-top: 0.5rem;
  }
  /* The chosen system's explanation, on a line of its own right below the picker. */
  .grid .wide {
    grid-column: 1 / -1;
    margin: -0.2rem 0 0;
  }
  .warnings li {
    color: var(--red);
  }
  details {
    margin: 0.3rem 0;
  }
  /* A result or status fits a narrow window beside the names. */
  td select {
    min-width: 0;
    max-width: 9rem;
  }
  /* On a phone-wide window the four columns of a Round must fit without scrolling sideways:
     Black is the column that would go out of sight. */
  @media (max-width: 30rem) {
    th,
    td {
      padding: 0.25rem 0.2rem;
    }
    td select {
      max-width: 5.5rem;
      padding-inline: 0.3rem;
    }
    /* Choosing White and Black needs the names whole: the selects take their columns. */
    table.pick td select {
      max-width: none;
      width: 100%;
    }
  }
  .dim {
    color: var(--dim);
    font-size: 0.9em;
    overflow-wrap: anywhere;
  }
  .error {
    color: var(--red);
  }
</style>
