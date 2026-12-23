<script>
  // Online Tournaments on Play with Friends: the Tournaments of the user's Clubs on the Bragd
  // server, joining one after reading its rules, the boards live, the standings, the
  // spectators' Chat and the director's controls. The server runs it and Rust reads it out
  // (online_tournaments.rs); this page only draws what it is handed. Its Games are played on
  // Play online below.
  import { onDestroy } from "svelte";
  import * as api from "./api.js";
  import { t, num } from "./i18n.svelte.js";
  import { ask } from "./confirm.js";
  import Scroll from "./Scroll.svelte";

  /** @type {any[]} */
  let list = $state([]);
  /** The open Tournament, by id or by a watch code. @type {any} */
  let tv = $state(null);
  let openId = $state(/** @type {string|null} */ (null));
  let watchCode = $state(/** @type {string|null} */ (null));
  /** An invite read: the Tournament it is for and its rules, waiting for the user to accept. @type {any} */
  let invite = $state(null);
  /** The user asked to join the open Tournament: its rules show first. */
  let joining = $state(false);
  let inviteCode = $state("");
  let watchInput = $state("");
  let line = $state("");
  let error = $state("");
  let busy = $state(false);
  /** The director's result correction: board, result and why. @type {any} */
  let fix = $state(null);
  /** The director's pairing by hand: [white, black] by player, and why. @type {any} */
  let edit = $state(null);
  /** A report from an open arena: the player's seat and what happened. @type {any} */
  let report = $state(null);
  /** A moderator's removal: the player's seat and why. @type {any} */
  let removing = $state(null);
  let notice = $state("");

  const run = async (/** @type {() => Promise<any>} */ f) => {
    busy = true;
    const v = await api.attempt(f, (e) => (error = e));
    busy = false;
    return v;
  };
  const refreshList = () => api.otList().then((v) => (list = v), () => {});
  const refresh = () => {
    if (openId) return api.otView(openId).then((v) => openId === v.id && (tv = v), (e) => (error = String(e)));
    if (watchCode) return api.otWatch(watchCode).then((v) => (tv = v), (e) => (error = String(e)));
    return refreshList();
  };
  refreshList();
  const timer = setInterval(refresh, 3000);
  onDestroy(() => clearInterval(timer));

  async function open(/** @type {string} */ id) {
    const v = await run(() => api.otView(id));
    if (v) [tv, openId, watchCode, joining, fix, edit] = [v, id, null, false, null, null];
  }
  async function watch(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const v = await run(() => api.otWatch(watchInput.trim()));
    if (v) [tv, openId, watchCode, watchInput] = [v, null, watchInput.trim(), ""];
  }
  function close() {
    [tv, openId, watchCode, joining, fix, edit, error, report, removing, notice] = [null, null, null, false, null, null, "", null, null, ""];
    refreshList();
  }
  async function readInvite(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const v = await run(() => api.otInvite(inviteCode.trim()));
    if (v) invite = { ...v, code: inviteCode.trim() };
  }
  async function join(/** @type {string} */ id, /** @type {string|null} */ code) {
    const v = await run(() => api.otJoin(id, code));
    if (v) [tv, openId, watchCode, invite, joining, inviteCode] = [v, id, null, null, false, ""];
  }
  const act = async (/** @type {string} */ what, /** @type {any} */ body = {}) => {
    const v = await run(() => api.otAct(tv.id, what, body));
    if (v) tv = v;
    return v;
  };
  async function withdraw() {
    if (await ask(t("online_tournaments.withdraw_confirm", { name: tv.name }), t("online_tournaments.withdraw"))) act("withdraw");
  }
  async function sendReport(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const name = T.players[report.seat]?.name;
    if (await run(() => api.friendsAct("reports", { name, reason: report.reason, tournament: tv.id }))) [report, notice] = [null, t("online_tournaments.reported")];
  }
  async function remove(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    const name = T.players[removing.seat]?.name ?? "";
    if (!(await ask(t("online_tournaments.remove_confirm", { name }), t("online_tournaments.remove")))) return;
    if (await act("remove", { seat: removing.seat, why: removing.why })) removing = null;
  }
  async function say(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    if (await act("say", { text: line })) line = "";
  }
  const sideBoards = () => tv && !watchCode && tv.boards.length && run(() => api.sideBoardsOpen(tv.id));
  function startEdit() {
    edit = { boards: tv.boards.map((/** @type {any} */ b) => [lastRound?.games[b.board]?.white ?? null, lastRound?.games[b.board]?.black ?? null]), why: "" };
  }
  async function keepPairing(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    if (await act("pairing", { pairs: edit.boards.filter((/** @type {any} */ b) => b[0] !== null && b[1] !== null), bye: null, why: edit.why })) edit = null;
  }
  async function correct(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    if (await act("result", { round: fix.round, board: fix.at, result: fix.result || null, why: fix.why })) fix = null;
  }
  // B opens the Side boards, as the button says; not while typing.
  function key(/** @type {KeyboardEvent} */ e) {
    const tag = /** @type {HTMLElement} */ (e.target)?.tagName;
    if (!tv || e.repeat || e.ctrlKey || e.metaKey || e.altKey || ["INPUT", "TEXTAREA", "SELECT"].includes(tag)) return;
    if (e.key.toLowerCase() === "b") {
      e.preventDefault();
      api.keyUsed();
      sideBoards();
    }
  }

  const T = $derived(tv?.table?.tournament);
  const lastRound = $derived(T?.played?.length ? T.played[T.played.length - 1] : null);
  const name = (/** @type {number} */ p) => T?.players[p]?.name ?? "";
  const clock = (/** @type {any} */ c, /** @type {number} */ side) => {
    if (!c) return "";
    const ms = c.left[side] ?? 0;
    const s = Math.floor(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };
  const minutes = (/** @type {number} */ s) => num(Math.ceil(s / 60));
  /** An arena's time: until it starts, until its last pairing, or its last Games played out. */
  const arenaTime = (/** @type {any} */ a) =>
    tv.status === "open"
      ? t("online_tournaments.arena.starts_in", { minutes: minutes(a.startsIn) })
      : tv.status === "over"
        ? t("online_tournaments.arena.minutes", { minutes: num(a.minutes) })
        : a.endsIn > 0
          ? t("online_tournaments.arena.ends_in", { minutes: minutes(a.endsIn) })
          : t("online_tournaments.arena.playing_out");
</script>

<svelte:window onkeydown={key} />

{#snippet rules(/** @type {string[]} */ lines)}
  <ul class="rules">
    {#each lines as l}<li>{l}</li>{/each}
  </ul>
{/snippet}

<section class="ot" aria-labelledby="ot-title">
  <h2 id="ot-title">{t("online_tournaments.title")}</h2>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if !tv}
    {#if !list.length}<p class="hint">{t("online_tournaments.none")}</p>{/if}
    <ul class="list">
      {#each list as x (x.id)}
        <li>
          <span><strong id="ot-{x.id}">{x.name}</strong> <small class="hint">· {x.club} · {x.variant} · {x.status}{#if x.arena} · {t("tournaments.system.arena")}{/if}{#if x.director} · {t("online_tournaments.you_direct")}{/if}{#if x.joined} · {t("online_tournaments.you_play")}{/if}</small></span>
          <button onclick={() => open(x.id)} disabled={busy} aria-describedby="ot-{x.id}">{t("online_tournaments.open")}</button>
        </li>
      {/each}
    </ul>
    <p class="hint">{t("online_tournaments.how_to_start")}</p>
    {#if invite}
      <div class="panel join" role="region" aria-labelledby="ot-invite">
        <h3 id="ot-invite">{t("online_tournaments.rules_of", { name: invite.name })}</h3>
        {@render rules(invite.rules)}
        <div class="form">
          <button class="primary" onclick={() => join(invite.id, invite.code)} disabled={busy}>{t("online_tournaments.accept_join")}</button>
          <button onclick={() => (invite = null)}>{t("common.cancel")}</button>
        </div>
      </div>
    {:else}
      <form class="form" onsubmit={readInvite}>
        <label class="field">{t("online_tournaments.invite_code")} <input bind:value={inviteCode} autocomplete="off" spellcheck="false" /></label>
        <button type="submit" disabled={busy || !inviteCode.trim()}>{t("online_tournaments.read_rules")}</button>
      </form>
    {/if}
    <form class="form" onsubmit={watch}>
      <label class="field">{t("online_tournaments.watch_code")} <input bind:value={watchInput} autocomplete="off" spellcheck="false" /></label>
      <button type="submit" disabled={busy || !watchInput.trim()}>{t("online_tournaments.watch")}</button>
    </form>
  {:else}
    <div class="bar">
      <h3>{tv.name}</h3>
      {#if tv.arena}
        <span class="hint">{t("tournaments.system.arena")} · {tv.variant} · {tv.statusText} · {arenaTime(tv.arena)} · {t("online_tournaments.arena.progress", { games: num(T.played.length), players: num(T.players.length) })}</span>
      {:else}
        <span class="hint">{tv.variant} · {tv.statusText} · {t("tournaments.progress", { paired: num(T.played.length), rounds: num(T.rounds), players: num(T.players.length) })}</span>
      {/if}
      <button onclick={close}>{t("online_tournaments.back")}</button>
      {#if !watchCode}<button onclick={sideBoards} disabled={busy || !tv.boards.length} title={t("online_tournaments.side_boards.hint")}>{t("online_tournaments.side_boards")} <kbd>B</kbd></button>{/if}
    </div>

    {#if tv.seat === null && !watchCode && tv.status !== "over"}
      {#if joining}
        <div class="panel join">
          <h4>{t("online_tournaments.rules_of", { name: tv.name })}</h4>
          {@render rules(tv.rules)}
          <div class="form">
            <button class="primary" onclick={() => join(tv.id, null)} disabled={busy}>{t("online_tournaments.accept_join")}</button>
            <button onclick={() => (joining = false)}>{t("common.cancel")}</button>
          </div>
        </div>
      {:else}
        <div class="form"><button class="primary" onclick={() => (joining = true)} disabled={busy}>{t("online_tournaments.join")}</button></div>
      {/if}
    {:else if tv.seat !== null}
      <div class="form">
        {#if tv.playerStatus === "withdrawn"}
          <p class="hint">{t("online_tournaments.withdrawn")}</p>
        {:else}
          {#if tv.playerStatus === "away"}
            <p class="notice" role="status">{t("online_tournaments.away")}</p>
            <button class="primary" onclick={() => act("ready")} disabled={busy}>{t("online_tournaments.check_in")}</button>
          {:else if tv.status === "running" && !tv.ready}
            <button class="primary" onclick={() => act("ready")} disabled={busy}>{t("online_tournaments.here")}</button>
          {:else if tv.playing}
            <p class="notice" role="status">{t("online_tournaments.your_game")}</p>
          {:else if tv.arena && tv.status === "running" && tv.arena.endsIn > 0}
            <p class="notice" role="status">{t("online_tournaments.arena.waiting")}</p>
          {/if}
          <button onclick={withdraw} disabled={busy || tv.status === "over"}>{t("online_tournaments.withdraw")}</button>
        {/if}
      </div>
      {#if tv.arena && tv.playerStatus !== "withdrawn" && tv.status !== "over"}<p class="hint">{t("online_tournaments.arena.queue_hint")}</p>{/if}
    {/if}

    <details>
      <summary>{t("online_tournaments.rules")}</summary>
      {@render rules(tv.rules)}
    </details>

    {#if notice}<p class="notice" role="status">{notice}</p>{/if}
    {#if tv.open && !watchCode}
      {#if report}
        <form class="panel edit" onsubmit={sendReport} aria-labelledby="ot-report">
          <h4 id="ot-report">{t("online_tournaments.report")}</h4>
          <label class="field">{t("tournaments.player")} <select bind:value={report.seat}>{#each T.players as p, k}{#if k !== tv.seat}<option value={k}>{p.name}</option>{/if}{/each}</select></label>
          <label class="field">{t("friends.report_reason")} <textarea bind:value={report.reason} maxlength="2000" rows="3"></textarea></label>
          <p class="hint">{t("online_tournaments.report_hint")}</p>
          <div class="form">
            <button class="primary" type="submit" disabled={busy || report.seat === null || !report.reason.trim()}>{t("friends.send_report")}</button>
            <button type="button" onclick={() => (report = null)}>{t("common.cancel")}</button>
          </div>
        </form>
      {:else}
        <div class="form"><button onclick={() => ([report, notice] = [{ seat: null, reason: "" }, ""])} disabled={busy || T.players.length < (tv.seat === null ? 1 : 2)}>{t("online_tournaments.report")}</button></div>
      {/if}
    {/if}

    {#if tv.moderator}
      <div class="panel director" role="region" aria-labelledby="ot-moderator">
        <h4 id="ot-moderator">{t("online_tournaments.moderator")}</h4>
        {#if tv.reports.length}
          <ul class="reports">
            {#each tv.reports as r}
              <li>
                <strong>{r.name ?? t("friends.deleted_player")}</strong> · {r.reason}
                {#if r.seat !== null && T.players[r.seat]?.status !== "withdrawn"}<button onclick={() => (removing = { seat: r.seat, why: r.reason.slice(0, 200) })} disabled={busy}>{t("online_tournaments.remove")}</button>{/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="hint">{t("online_tournaments.no_reports")}</p>
        {/if}
        {#if removing}
          <form class="edit" onsubmit={remove}>
            <label class="field">{t("tournaments.player")} <select bind:value={removing.seat}>{#each T.players as p, k}{#if p.status !== "withdrawn"}<option value={k}>{p.name}</option>{/if}{/each}</select></label>
            <label class="field">{t("online_tournaments.why")} <input bind:value={removing.why} required maxlength="200" /></label>
            <div class="form">
              <button class="primary" type="submit" disabled={busy || removing.seat === null || !removing.why.trim()}>{t("online_tournaments.remove")}</button>
              <button type="button" onclick={() => (removing = null)}>{t("common.cancel")}</button>
            </div>
          </form>
        {:else}
          <div class="form"><button onclick={() => (removing = { seat: null, why: "" })} disabled={busy || !T.players.length}>{t("online_tournaments.remove_player")}</button></div>
        {/if}
        <p class="hint">{t("online_tournaments.remove_hint")}</p>
      </div>
    {/if}

    {#if tv.director}
      <div class="panel director" role="region" aria-labelledby="ot-director">
        <h4 id="ot-director">{t("online_tournaments.director")}</h4>
        {#if tv.pairingDue !== null}<p class="notice" role="status">{t("online_tournaments.pairing_due", { minutes: minutes(tv.pairingDue) })}</p>{/if}
        {#if tv.forfeitDue !== null}<p class="notice" role="status">{t("online_tournaments.forfeit_due", { minutes: minutes(tv.forfeitDue) })}</p>{/if}
        {#if tv.blocked && tv.status === "running" && !lastRound}<p class="hint">{tv.blocked}</p>{/if}
        <div class="form">
          {#if tv.status === "open"}<button class="primary" onclick={() => act("start")} disabled={busy}>{t(tv.arena ? "online_tournaments.arena.start_now" : "online_tournaments.start")}</button>{/if}
          {#if tv.status === "running" && !tv.arena}<button onclick={() => act("pause")} disabled={busy}>{t("online_tournaments.pause")}</button>{/if}
          {#if tv.status === "paused"}<button class="primary" onclick={() => act("resume")} disabled={busy}>{t("online_tournaments.resume")}</button>{/if}
          {#if tv.pairingDue !== null || tv.forfeitDue !== null}<button class="primary" onclick={() => act("approve")} disabled={busy}>{t("online_tournaments.approve")}</button>{/if}
          {#if !tv.arena && tv.boards.length && tv.boards.every((/** @type {any} */ b) => b.status === "waiting") && !edit}<button onclick={startEdit} disabled={busy}>{t("online_tournaments.change_pairing")}</button>{/if}
        </div>
        <!-- An open arena has no Club members to link, and needs no invite. -->
        {#if !tv.open}<p class="hint">{t("online_tournaments.invite_is", { code: tv.invite ?? "" })}</p>{/if}
        <div class="form">
          <label class="check"><input type="checkbox" checked={tv.watch !== null} onchange={(e) => act("watch", { on: e.currentTarget.checked })} disabled={busy} /> {t("online_tournaments.public_watch")}</label>
          {#if tv.watch}<code>{tv.watch}</code>{/if}
        </div>
        <p class="hint">{t("online_tournaments.public_watch_hint")}</p>
        {#if edit}
          <form class="edit" onsubmit={keepPairing}>
            {#each edit.boards as b, i}
              <div class="form">
                <span>{t("online_tournaments.board_n", { n: num(i + 1) })}</span>
                {#each [0, 1] as side}
                  <label class="field"
                    >{t(side === 0 ? "online_tournaments.white" : "online_tournaments.black")}
                    <select bind:value={b[side]}>{#each T.players as p, k}<option value={k}>{p.name}</option>{/each}</select></label
                  >
                {/each}
              </div>
            {/each}
            <label class="field">{t("online_tournaments.why")} <input bind:value={edit.why} required maxlength="200" /></label>
            <div class="form">
              <button class="primary" type="submit" disabled={busy || !edit.why.trim()}>{t("online_tournaments.keep_pairing")}</button>
              <button type="button" onclick={() => (edit = null)}>{t("common.cancel")}</button>
            </div>
          </form>
        {/if}
        {#if !tv.open}<details>
          <summary id="ot-members">{t("online_tournaments.members")}</summary>
          <p class="hint">{t("online_tournaments.members_hint")}</p>
          <Scroll by="ot-members">
            <table>
              <tbody>
                {#each tv.members as m (m.member)}
                  <tr>
                    <td>{m.name}</td>
                    <td>
                      <select aria-label={t("online_tournaments.account_of", { name: m.name })} value={m.account ?? ""} onchange={(e) => (e.currentTarget.value ? act("link", { member: m.member, name: e.currentTarget.value }) : act("unlink", { member: m.member }))} disabled={busy}>
                        <option value="">{t("online_tournaments.not_linked")}</option>
                        {#each tv.accounts as a}<option value={a}>{a}</option>{/each}
                      </select>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </Scroll>
        </details>{/if}
      </div>
    {/if}

    {#if tv.boards.length}
      <h4 id="ot-boards">{tv.arena ? t("online_tournaments.arena.games_on") : t("online_tournaments.round_n", { n: num(T.played.length) })}</h4>
      <Scroll by="ot-boards">
        <table class="boards">
          <tbody>
            {#each tv.boards as b (b.board)}
              <tr>
                <td class="num">{num(b.board + 1)}</td>
                <td>{b.white} <small class="hint">{clock(b.clock, b.whiteSeat)}</small></td>
                <td>{b.black} <small class="hint">{clock(b.clock, 1 - b.whiteSeat)}</small></td>
                <td>{#if b.score && !b.result}{num(b.score[0])}–{num(b.score[1])} · {/if}{b.result || b.statusText}</td>
                {#if tv.director}<td><button onclick={() => (fix = { board: b.board, round: b.round, at: b.at, result: "", why: "" })} disabled={busy}>{t("online_tournaments.set_result")}</button></td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </Scroll>
      {#if fix}
        <form class="form" onsubmit={correct}>
          <label class="field"
            >{t("online_tournaments.board_n", { n: num(fix.board + 1) })}
            <select bind:value={fix.result} required>
              <option value=""></option>
              {#each tv.table.outcomes as o}<option value={o}>{t(`tournaments.outcome.${o}`)}</option>{/each}
            </select></label
          >
          <label class="field">{t("online_tournaments.why")} <input bind:value={fix.why} required maxlength="200" /></label>
          <button class="primary" type="submit" disabled={busy || !fix.result || !fix.why.trim()}>{t("online_tournaments.keep_result")}</button>
          <button type="button" onclick={() => (fix = null)}>{t("common.cancel")}</button>
        </form>
      {/if}
    {/if}

    {#if tv.table.standings.length}
      <h4 id="ot-standings">{t("tournaments.tab.standings")}</h4>
      <Scroll by="ot-standings">
        <table>
          <thead><tr><th>{t("tournaments.rank")}</th><th>{t("tournaments.player")}</th><th>{t("tournaments.points")}</th></tr></thead>
          <tbody>
            {#each tv.table.standings as s (s.player)}
              <tr class:me={s.player === tv.seat}><td class="num">{s.rank}</td><td>{name(s.player)}{#if tv.streaks[s.player]} <small class="streak">{t("online_tournaments.arena.streak")}</small>{/if}</td><td class="num">{s.points}</td></tr>
            {/each}
          </tbody>
        </table>
      </Scroll>
    {/if}

    {#if tv.chat}
      <h4>{t("online_tournaments.chat")}</h4>
      <p class="hint">{t("online_tournaments.chat_hint")}</p>
      <ul class="chat" aria-live="polite">
        {#each tv.chat as l, i (i)}<li class:mine={l.mine}><strong>{l.name}</strong> {l.text}</li>{/each}
      </ul>
      <form class="form" onsubmit={say}>
        <label class="field">{t("online_tournaments.say")} <input bind:value={line} maxlength="500" autocomplete="off" /></label>
        <button type="submit" disabled={busy || !line.trim()}>{t("online_tournaments.send")}</button>
      </form>
    {:else if tv.playing}
      <p class="hint">{t("online_tournaments.chat_hidden")}</p>
    {/if}
  {/if}
</section>

<style>
  .ot {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  h2 {
    font-size: 1.1rem;
    margin: 0.4rem 0 0.3rem;
  }
  h3,
  h4 {
    margin: 0.5rem 0 0.2rem;
  }
  h3 {
    font-size: 1.05rem;
  }
  h4 {
    font-size: 0.98rem;
  }
  .hint {
    color: var(--dim);
  }
  .error {
    color: var(--red);
  }
  .bar,
  .form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    align-items: center;
  }
  .field,
  .check {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }
  .field input {
    width: 12rem;
    max-width: 100%;
  }
  .list,
  .chat,
  .rules {
    padding: 0;
    margin: 0;
  }
  .list,
  .chat {
    list-style: none;
  }
  .rules {
    padding-left: 1.2rem;
  }
  .list li {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    align-items: center;
    padding: 0.3rem 0;
    border-bottom: 1px solid var(--border);
  }
  .list li > span {
    flex: 1 1 10rem;
  }
  .panel.director,
  .panel.join {
    border-left: 3px solid var(--accent);
    padding-left: 0.6rem;
  }
  table {
    border-collapse: collapse;
  }
  td,
  th {
    padding: 0.2rem 0.5rem;
    text-align: left;
    border-bottom: 1px solid var(--border);
  }
  .num {
    text-align: right;
  }
  tr.me td {
    font-weight: 600;
  }
  .streak {
    color: var(--accent);
    margin-left: 0.4em;
  }
  .chat li {
    padding: 0.15rem 0;
  }
  .chat li.mine strong {
    color: var(--accent);
  }
  code {
    overflow-wrap: anywhere;
  }
  kbd {
    font-size: 0.8em;
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 0.25em;
  }
</style>
