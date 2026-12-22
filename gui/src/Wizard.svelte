<script>
  // The install wizard and, after an upgrade, the tour cards, in one frame (bragd_core::wizard
  // and ::tour). Six steps, each skippable and naming its Settings area: choices in steps 1, 2
  // and 6 are saved at once, as in Settings; the Knowledge downloads start only with Done.
  // Closed in any way, it is not shown by itself again.
  import * as api from "./api.js";
  import { t, tn } from "./i18n.svelte.js";
  import Picker from "./Picker.svelte";
  import { guide, startWalk } from "./guide.svelte.js";
  import FamilyToggles from "./FamilyToggles.svelte";
  import { modal } from "./choice.js";

  /** @type {{ snap: any, save: (name: string, value: any) => Promise<any>, only: (family: string) => Promise<any>, go: (page: any) => void }} */
  let { snap, save, only, go } = $props();

  const tour = !guide.wizard;
  /** A tour card whose feature has a walkthrough offers it. @type {any[]} */
  let walks = $state([]);
  if (tour) api.walkList().then((w) => (walks = w));
  const walkOf = (/** @type {string} */ id) => walks.find((w) => w.feature === id);
  /** @type {any} */
  let data = $state(null);
  let step = $state(0);
  /** @type {string[]} */
  let chosen = $state([]);
  /** @type {any} */
  let info = $state(null);
  let busy = $state(false);
  // Step 2: the full list of switches instead of one button per Family.
  let several = $state(false);
  // The Online step's sign-in to each server for the Families that are on (bragd-online): the
  // browser opens the server's own page.
  /** The name signed in as, by server. @type {Record<string, string>} */
  let signedIn = $state({});
  let signingIn = $state("");
  let signInError = $state("");
  async function signIn(/** @type {string} */ server) {
    signingIn = server;
    try {
      signedIn[server] = (await api.onlineSignIn(server)).signedIn ?? "";
      signInError = "";
    } catch (e) {
      signInError = String(e);
    }
    signingIn = "";
  }
  const shownIds = $derived(snap.families.filter((/** @type {any} */ f) => f.shown).map((/** @type {any} */ f) => f.id));
  // One click: that Family alone, then the next step (whose Engines and downloads follow it).
  const pickOnly = (/** @type {string} */ id) => only(id).then(() => open(true)).then(() => step++);

  // `fresh`: the Families changed, so the downloads ticked are those offered for them now; a
  // download of a Family turned off stays chosen otherwise, unseen.
  const open = (fresh = false) =>
    api.wizardOpen().then((d) => {
      if (!data || fresh) chosen = d.ticked;
      data = d;
    });
  if (!tour) open();
  $effect(() => {
    if (data) api.wizardChosen($state.snapshot(chosen)).then((c) => (info = c));
  });

  const count = $derived(tour ? guide.cards.length : (data?.steps.length ?? 6));
  const current = $derived(tour ? null : data?.steps[step]);
  const opt = (/** @type {string} */ name) => snap.settings.find((/** @type {any} */ o) => o.name === name);
  const last = $derived(step + 1 >= count);

  /** The Family whose Learn to play opens once the setup is done or closed, picked on the Families step. */
  let learnAfter = $state("");
  const learnNext = () => learnAfter && go({ kind: "item", family: learnAfter, item: "learn" });

  function close() {
    if (tour) api.tourSeen();
    else if (!busy) api.wizardSeen();
    guide.wizard = false;
    guide.cards = [];
    learnNext();
  }
  async function done() {
    if (tour) return close();
    busy = true;
    const failed = await api.wizardDone($state.snapshot(chosen)).catch((e) => [String(e)]);
    guide.notices = [...guide.notices, ...failed.map((text, i) => ({ id: `local:wizard-${i}`, text, settings: "knowledge" }))];
    guide.wizard = false;
    learnNext();
  }
  const next = () => (last ? done() : step++);
  function skip() {
    if (current?.id === "knowledge") chosen = [];
    if (last) close();
    else step++;
  }
  function settings(/** @type {string} */ area) {
    close();
    go({ kind: "settings", area });
  }
  const theme = (/** @type {string} */ name, /** @type {string} */ value) => save(name, value).then(() => open());
  const tick = (/** @type {string} */ id, /** @type {boolean} */ on) => (chosen = on ? [...chosen, id] : chosen.filter((c) => c !== id));

</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<!-- Escape closes it through the window's keys above; a click beside it closes nothing, so a stray
     click does not end the setup. -->
<dialog class="wizard panel" aria-labelledby="wizard-title" {@attach modal} oncancel={(e) => e.preventDefault()}>
  <header>
    <h2 id="wizard-title">
      {#if tour}{t("sidebar.whats_new")} · {t("whats_new.card", { n: step + 1, of: count })}{:else}{current?.title ?? ""}{/if}
    </h2>
    <button class="x" onclick={close} title={t("wizard.close")} aria-label={t("wizard.close")}>×</button>
  </header>

  <!-- Focusable, so a step with nothing to press (Engines, all found or counted) still scrolls by keys. -->
  <!-- The focus starts on the step, so a screen reader reads it before the buttons. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_autofocus -->
  <div class="body" tabindex="0" autofocus role="region" aria-labelledby="wizard-title">
    {#if tour}
      {@const c = guide.cards[step]}
      <p class="version">{t("whats_new.version", { version: c.version })}</p>
      <h3>{c.title}</h3>
      <p class="lead">{c.text}</p>
      {#if walkOf(c.id)}<button onclick={() => (close(), startWalk(walkOf(c.id), snap, go))}>{t("walk.walk_me")}</button>{/if}
    {:else if current?.id === "welcome"}
      <p class="lead">{t("wizard.welcome")}</p>
      <div class="welcome">
        <div class="col">
          <span>{t("wizard.languages")}</span>
          <Picker value={opt("language").value} choices={opt("language").choices} label={t("wizard.languages")} onchange={(v) => save("language", v).then(() => open())} />
        </div>
        <div class="col">
          <span>{t("setting.theme")}</span>
          <div class="swatches" role="radiogroup" aria-label={t("setting.theme")}>
            {#each data.themes as s (s.id)}
              <button class="sw" role="radio" aria-checked={opt("theme").value === s.id} class:on={opt("theme").value === s.id} style:background={s.bg} style:color={s.fg} onclick={() => theme("theme", s.id)}>
                <b style:color={s.accent}>Aa</b><small>{s.label}</small>
              </button>
            {/each}
          </div>
          <Picker value={opt("theme").value} choices={opt("theme").choices} label={t("setting.theme")} onchange={(v) => theme("theme", v)} />
          <span>{t("setting.board_theme")}</span>
          <div class="swatches" role="radiogroup" aria-label={t("setting.board_theme")}>
            {#each data.boards as s (s.id)}
              <button class="sw board" role="radio" aria-checked={opt("board_theme").value === s.id} class:on={opt("board_theme").value === s.id} onclick={() => theme("board_theme", s.id)}>
                <span class="mini" aria-hidden="true">
                  {#each [0, 1, 2, 3, 4, 5, 6, 7, 8] as i}<i style:background={i % 2 ? s.fg : s.bg}></i>{/each}
                </span>
                <small>{s.label}</small>
              </button>
            {/each}
          </div>
        </div>
        <div class="col preview" aria-label={t("wizard.preview")}>
          <span>{t("wizard.preview")}</span>
          <div class="sample">
            <b>Bragd</b>
            <span class="dim">{t("tour.families.title")}</span>
            <span class="board" aria-hidden="true">
              {#each Array(16) as _, i}<i class:dark={(i + Math.floor(i / 4)) % 2 === 1}></i>{/each}
            </span>
            <i class="accent" aria-hidden="true"></i>
          </div>
        </div>
      </div>
    {:else if current?.id === "families"}
      <p class="lead">{t("wizard.families")}</p>
      {#if several}
        <p>{t("wizard.several_lead")}</p>
        <FamilyToggles {snap} save={(n, v) => save(n, v).then(() => open(true))} />
      {:else}
        <div class="only">
          {#each snap.families as f (f.id)}
            <button aria-pressed={shownIds.length === 1 && shownIds[0] === f.id} onclick={() => pickOnly(f.id)}>{t("wizard.only", { family: f.name })}</button>
          {/each}
          <button aria-pressed={!guide.first && shownIds.length > 1} onclick={() => (several = true)}>{t("wizard.several")}</button>
        </div>
      {/if}
      <p>{t("wizard.learn")}</p>
      <div class="only">
        {#each snap.families.filter((/** @type {any} */ f) => f.shown) as f (f.id)}
          <button aria-pressed={learnAfter === f.id} onclick={() => (learnAfter = learnAfter === f.id ? "" : f.id)}>{t("wizard.learn_family", { family: f.name })}</button>
        {/each}
      </div>
    {:else if current?.id === "engines"}
      <p class="lead">{t("wizard.engines")}</p>
      {#each data.engines as f}
        {@const found = f.engines.filter((/** @type {any} */ e) => e.installed)}
        {@const images = f.engines.filter((/** @type {any} */ e) => !e.installed && e.image).length}
        {@const byHand = f.engines.filter((/** @type {any} */ e) => !e.installed && !e.image).length}
        <h3>{f.name}</h3>
        {#if !f.engines.length}<p class="dim">{t("wizard.bot")}</p>{/if}
        {#if found.length}
          <ul>
            {#each found as e}
              <li><b>{e.name}</b>: <span class="ok">{t("wizard.engine_found", { path: e.installed })}</span></li>
            {/each}
          </ul>
        {/if}
        {#if images}<p class="dim">{tn("wizard.engines_images", images, { family: f.name })}</p>{/if}
        {#if byHand}<p class="dim">{tn("wizard.engines_by_hand", byHand, { family: f.name })}</p>{/if}
      {:else}
        <p>{t("wizard.engines_none")}</p>
      {/each}
    {:else if current?.id === "knowledge"}
      <p class="lead">{t("wizard.knowledge")}</p>
      {#snippet offer(/** @type {any} */ o)}
        <li>
          <label>
            <input type="checkbox" checked={chosen.includes(o.id)} onchange={(e) => tick(o.id, e.currentTarget.checked)} />
            <b>{o.name}</b>
            {#if o.recommended}<span class="badge">{t("wizard.recommended")}</span>{/if}
            <span class="dim">{o.size}</span>
          </label>
          {#if o.note}<p class:warn={o.big} class="note">{o.note}</p>{/if}
        </li>
      {/snippet}
      <ul class="offers">
        {#each data.offers.filter((/** @type {any} */ o) => !o.list) as o (o.id)}{@render offer(o)}{/each}
      </ul>
      <!-- Under the Sources it is about, not under the rating lists. -->
      {#if data.coming}<p class="dim">{data.coming}</p>{/if}
      {#if opt("tablebases_online")?.listed}
        <label class="check"><input type="checkbox" checked={opt("tablebases_online").value} onchange={(e) => save("tablebases_online", e.currentTarget.checked)} /> {opt("tablebases_online").label}</label>
        <p class="dim">{opt("tablebases_online").hint}</p>
      {/if}
      {#if data.offers.some((/** @type {any} */ o) => o.list)}
        <h4>{t("clubs.lists")}</h4>
        <ul class="offers">
          {#each data.offers.filter((/** @type {any} */ o) => o.list && !o.more) as o (o.id)}{@render offer(o)}{/each}
        </ul>
      {/if}
      {#if data.offers.some((/** @type {any} */ o) => o.more)}
        <details>
          <summary>{t("source.more_lists")}</summary>
          <ul class="offers">
            {#each data.offers.filter((/** @type {any} */ o) => o.more) as o (o.id)}{@render offer(o)}{/each}
          </ul>
        </details>
      {/if}
      {#if data.offers.length === 0}
        <p><b>{t("wizard.no_offers")}</b></p>
      {:else if info}
        <p><b>{info.totals.text}</b></p>
        {#if info.totals.warning}<p class="warn" role="alert">{info.totals.warning}</p>{/if}
      {/if}
    {:else if current?.id === "online"}
      <p class="lead">{data.online.length ? t("wizard.online", { servers: data.online.map((/** @type {any} */ o) => o.name).join(", ") }) : t("wizard.online_none")}</p>
      {#each data.online as o}
        {#if !o.ready}
          <p class="dim">{t("online.error.not_registered", { server: o.name })}</p>
        {:else if signedIn[o.id]}
          <p>{o.name}: {t("online.signed_in_as", { name: signedIn[o.id] })}</p>
        {:else}
          <p><button onclick={() => signIn(o.id)} disabled={!!signingIn}>{signingIn === o.id ? t("online.signing_in") : t("online.sign_in", { server: o.name })}</button></p>
        {/if}
      {/each}
      {#if signInError}<p class="warn" role="alert">{signInError}</p>{/if}
      {#if data.servers.length}<p>{t("wizard.online_sites")}</p>{/if}
      <ul>
        {#each data.servers as url}<li><button class="link" onclick={() => api.openUrl(url)}>{url.replace(/^https:\/\/(www\.)?|\/$/g, "")}</button></li>{/each}
      </ul>
    {:else if current?.id === "helper"}
      <p class="lead">{t("wizard.helper")}</p>
      <label class="check"><input type="checkbox" checked={opt("start_with_session").value} onchange={(e) => save("start_with_session", e.currentTarget.checked)} /> {opt("start_with_session").label}</label>
      <p class="dim">{opt("start_with_session").hint}</p>
      {#if info}
        <p><b>{t("wizard.summary")}</b></p>
        <ul>{#each info.summary as line}<li>{line}</li>{/each}</ul>
        {#if info.totals.warning}<p class="warn" role="alert">{info.totals.warning}</p>{/if}
      {/if}
    {/if}
  </div>
  <!-- Outside the scrolled body, so it never hides behind the footer on a short window. -->
  {#if current?.later}
    <p class="later">{#if current.link}<button class="link" onclick={() => settings(current.area)}>{current.later}</button>{:else}{current.later}{/if}</p>
  {/if}

  <footer>
    <ol class="dots" aria-hidden="true">
      {#each Array(count) as _, i}<li class:on={i === step}></li>{/each}
    </ol>
    {#if step > 0}<button onclick={() => step--}>{t("wizard.back")}</button>{/if}
    {#if !tour}<button onclick={skip} disabled={busy}>{t("wizard.skip")}</button>{/if}
    <button class="primary" onclick={next} disabled={busy || (!tour && !data)}>
      {busy ? t("wizard.starting") : last ? t("wizard.done") : t("wizard.next")}
    </button>
  </footer>
</dialog>

<style>
  .wizard {
    color: var(--fg);
    flex-direction: column;
    width: min(46rem, calc(100vw - 1.2rem));
    max-height: calc(100vh - 1.2rem);
    padding: 0;
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  .wizard[open] {
    display: flex;
  }
  .wizard::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  @media (prefers-reduced-motion: no-preference) {
    .wizard {
      animation: rise 0.18s ease-out;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(0.6rem);
    }
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 1rem;
  }
  header {
    border-block-end: 1px solid var(--border);
  }
  footer {
    border-block-start: 1px solid var(--border);
    flex-wrap: wrap;
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 1.1rem;
  }
  h3 {
    margin: 0.4rem 0 0.2rem;
    font-size: 1rem;
  }
  .x {
    border: none;
    background: none;
    font-size: 1.3rem;
    padding: 0 0.4rem;
  }
  .body {
    flex: 1;
    overflow: auto;
    padding: 0.8rem 1.1rem;
  }
  .body p {
    margin: 0 0 0.6rem;
  }
  .later {
    margin: 0;
    padding: 0.4rem 1.1rem;
  }
  .lead {
    font-size: 1.05em;
  }
  .version {
    color: var(--dim);
  }
  .dim {
    color: var(--dim);
  }
  .ok {
    color: var(--green);
  }
  .warn {
    color: var(--red);
  }
  .note {
    font-size: 0.9em;
    margin: 0.1rem 0 0 1.6rem !important;
    color: var(--dim);
  }
  /* Red darkened towards the text colour: a warning stays readable on the panel. */
  .note.warn {
    color: color-mix(in srgb, var(--red) 65%, var(--fg));
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    text-align: start;
  }
  .only {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: 0.5rem;
    margin-block-end: 0.6rem;
  }
  .only button {
    padding: 0.6rem 0.8rem;
    text-align: start;
  }
  .only button[aria-pressed="true"] {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .welcome {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
    gap: 1rem;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .col > span {
    font-weight: 600;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .sw {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 5.6rem;
    padding: 0.3rem;
    border: 1px solid var(--border);
  }
  .sw small {
    font-size: 0.72em;
    text-align: center;
  }
  .sw.on {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .sw.board {
    background: var(--raised);
    color: var(--fg);
  }
  .mini {
    display: grid;
    grid-template-columns: repeat(3, 0.9rem);
  }
  .mini i,
  .board i {
    display: block;
    aspect-ratio: 1;
  }
  .sample {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    align-items: flex-start;
    padding: 0.7rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: var(--r);
  }
  .sample .board {
    display: grid;
    grid-template-columns: repeat(4, 1.6rem);
    border: 1px solid var(--border);
  }
  .sample .board i {
    background: var(--board-light);
  }
  .sample .board i.dark {
    background: var(--board-dark);
  }
  /* The Theme's accent as a swatch: a button here would look like one to press. */
  .sample .accent {
    display: block;
    width: 6.4rem;
    height: 0.6rem;
    border-radius: var(--r-pill);
    background: var(--accent);
  }
  ul {
    margin: 0 0 0.6rem;
    padding-inline-start: 1.2rem;
  }
  li {
    margin-block-end: 0.3rem;
  }
  .offers {
    list-style: none;
    padding: 0;
  }
  .badge {
    font-size: 0.75em;
    padding: 0.05rem 0.45rem;
    border-radius: var(--r-pill);
    background: var(--accent);
    color: var(--accent-fg);
  }
  .check {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    font-weight: 600;
  }
  .dots {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .dots li {
    width: 0.55rem;
    height: 0.55rem;
    margin: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--fg) 25%, transparent);
  }
  .dots li.on {
    background: var(--accent);
  }
</style>
