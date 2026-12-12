<script>
  // Play against yourself or an Engine, and Analyse: a Game of one Variant of the Family. The
  // record is a list of entries; Rust replays it and hands back the board, the legal moves and
  // the result, and an Engine's move as an entry. A click picks one of those moves; nothing here
  // knows a rule.
  import * as api from "./api.js";
  import { t } from "./i18n.svelte.js";
  import Picker from "./Picker.svelte";
  import { gates, groups, movesOf, movesTo, plainMoves, sideways as onSide, wide } from "./board.js";
  import { playKey } from "./keys.js";
  import Board from "./Board.svelte";
  import UrDice from "./UrDice.svelte";
  import BackgammonBoard from "./BackgammonBoard.svelte";
  import Analysis from "./Analysis.svelte";
  import Known from "./Known.svelte";
  import { current, handed } from "./current.svelte.js";
  import { guide, actionRan } from "./guide.svelte.js";
  import { choice } from "./choice.js";

  /** @type {{ family: any, mode?: "play" | "analyse", go: (page: any) => void }} */
  let { family, mode = "play", go } = $props();
  const uid = $props.id();
  /** The Engines page of this Family, where more engines are got. */
  const moreEngines = () => go({ kind: "item", family: family.id, item: "engines" });
  const analyse = $derived(mode === "analyse");
  /** The review's mark of each entry. @type {string[]} */
  let marks = $state([]);
  /** What each mark means, worded. @type {string[]} */
  let titles = $state([]);
  /** Who plays the other Side: yourself, or an Engine. */
  let opponent = $state("self");
  /** The Engine's Side: 1 the second, 0 the first. */
  let engineSeat = $state(1);
  let thinkMs = $state(1000);
  let skill = $state(20);
  /** The Engines there to run (Bragd's own Bot among them), and whether more could be got. @type {{engines: {key: string, name: string}[], more: boolean, sides: string[]}} */
  let choices = $state({ engines: [], more: false, sides: [] });
  /** Settings → Look: a throw that leaves one legal move plays it by itself. */
  let forcedOn = $state(true);
  /** The shortcut modifier, as Rust names it for this system: Ctrl, or ⌘ on macOS. */
  let mod = $state({ label: "Ctrl", aria: "Control" });
  api.snapshot().then((s) => {
    forcedOn = s.settings.find((/** @type {any} */ o) => o.name === "play_forced")?.value !== false;
    mod = { label: s.modifier, aria: s.modifierAria };
  });
  /** The piece sliding to its square while a move is played. @type {any} */
  let glide = $state(null);
  /** How long the dice stay in view before a forced or an Engine's move. */
  const PAUSE = 600;
  const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  /** The servers that play the Families that are on (Play online). @type {any[]} */
  let online = $state([]);
  api.onlineServers().then((o) => (online = o));
  let engineKey = $state("");
  let thinking = $state(false);

  const variants = $derived(family.variants.filter((/** @type {any} */ v) => v.on));
  let key = $state("");
  /** @type {string | null} */
  let initial = $state(null);
  /** @type {string[]} */
  let entries = $state([]);
  /** The Chess960 array the Game started from, 0–959. @type {number | null} */
  let array = $state(null);
  /** @type {any} */
  let st = $state(null);
  // A Game under way keeps Tips away.
  $effect(() => {
    guide.live = !analyse && entries.length > 0 && !st?.outcome;
    return () => (guide.live = false);
  });
  // The board fits the window's height as well as its width: whatever the height left under
  // the bar and the trays allows, times the board's own width to height.
  let gameH = $state(0);
  let innerWidth = $state(window.innerWidth);
  /** The trays' heights, by seat. @type {number[]} */
  let trayH = $state([0, 0]);
  const aspect = $derived(!st ? 1 : family.id === "backgammon" ? 14.2 / 11.9 : (st.board.files + 0.16) / (st.board.ranks + 0.16));
  // A track four times longer than wide (Aseb) lies on its side on a narrow window, at most 70 %
  // of the window high, so its cells are big enough to hit.
  const sideways = $derived(!!st && onSide(family, st.board, innerWidth));
  const long = $derived(!!st && wide(family, st.board, innerWidth));
  const fit = $derived(long ? `calc((100vh - 18rem) * ${aspect})` : innerWidth > 760 && gameH ? `${Math.max(180, (gameH - trayH[0] - trayH[1] - 12) * aspect)}px` : null);
  /** A square, a piece dropped from hand, or a Seirawan piece to gate (with its square once
   * chosen). @type {{from?: string, drop?: string, gate?: string} | null} */
  let sel = $state(null);
  /** @type {any[]} */
  let choose = $state([]);
  /** Backgammon: the checkers moved so far in the turn being played, such as `13/8`. @type {string[]} */
  let part = $state([]);
  let error = $state("");
  let flipped = $state(false);
  /** Go: the stones marked dead while scoring. @type {string[]} */
  let dead = $state([]);

  // A Game handed over from a replay; else, a new Family or its chosen Variant turned off:
  // start that Family's first Variant.
  $effect(() => {
    const h = analyse ? handed[family.id] : null;
    if (h && variants.some((/** @type {any} */ v) => v.key === h.variant)) {
      delete handed[family.id];
      key = h.variant;
      setUp(h.initial, h.entries);
    } else if (!variants.some((/** @type {any} */ v) => v.key === key) && variants.length) newGame(variants[0].key);
  });

  const side = (/** @type {any} */ seat) => t(`side.${seat.name.toLowerCase()}`);
  const targets = $derived(st ? [...new Set(movesOf(st, sel).map((m) => m.to).filter(Boolean))] : []);
  const scoring = $derived(st?.moves.some((/** @type {any} */ m) => m.wire === "dead:"));

  /** The state `p` gives; `then` runs first, so the record and the state it shows change
   * together (an Engine's turn reads both: asked between them, it got the old record). */
  async function load(/** @type {Promise<any>} */ p, then = () => {}) {
    try {
      const s = await p;
      part = [];
      then();
      st = s;
      error = "";
    } catch (e) {
      error = String(/** @type {any} */ (e)?.reason ?? e);
    }
    sel = null;
    choose = [];
  }

  // The Game played here is the one Analyse can take up.
  $effect(() => {
    if (!analyse && key) current[family.id] = { variant: key, initial, entries: [...entries] };
  });
  // The Engines that can take a Side, for this Variant.
  $effect(() => {
    if (!analyse && key)
      api.engineChoices(key).then((c) => {
        choices = { ...c, engines: [...c.engines, ...(c.bot ? [c.bot] : [])] };
        engineKey = c.default ?? c.engines[0]?.key ?? c.bot?.key ?? "";
        if (!c.engines.length) opponent = "self";
      });
  });

  // On the Engine's turn it throws (backgammon), takes a double offered, or moves; Rust gives
  // its move as an entry.
  $effect(() => {
    if (analyse || opponent !== "engine" || !st || st.outcome || thinking || error) return;
    if (st.toMove?.index !== engineSeat) return;
    thinking = true;
    const g = { variant: key, initial, entries: [...entries] };
    const done = () => (thinking = false);
    if (st.awaiting === "throw") doThrow().finally(done);
    else if (st.moves.some((/** @type {any} */ m) => m.wire === "take")) playEntry("take").finally(done);
    else
      // In a race the dice show a moment before the Engine moves.
      new Promise((ok) => setTimeout(ok, family.race ? PAUSE : 0))
        .then(() => api.engineMove(g, engineKey || null, thinkMs, skill))
        .then((m) => slideAndPlay(m.entry))
        .catch((e) => (error = String(e)))
        .finally(done);
  });

  // Leaving Play stops the Engine's move under way.
  $effect(() => () => api.engineMoveStop());

  // A throw that leaves one legal move: the dice show, then Rust's one move plays by itself.
  $effect(() => {
    if (analyse || !forcedOn || !st?.forced || thinking || error) return;
    if (opponent === "engine" && st.toMove?.index === engineSeat) return;
    const at = entries.length + part.length;
    const forced = st.forced;
    // Backgammon's one next checker move is a step of the turn; anything else is an entry.
    const checker = st.steps?.some((/** @type {any} */ m) => m.wire === forced);
    thinking = true;
    setTimeout(() => {
      if (entries.length + part.length !== at) thinking = false;
      else (checker ? step(forced) : slideAndPlay(forced)).finally(() => (thinking = false));
    }, PAUSE);
  });

  /** Plays `entry`, first sliding its piece along the cells it passes (not with reduced motion,
   * nor on a backgammon board). The cells come from Rust: a track's path, or the move's ends. */
  async function slideAndPlay(/** @type {string} */ entry) {
    const m = st?.moves.find((/** @type {any} */ x) => x.wire === entry);
    if (m && !still && family.id !== "backgammon" && st.toMove) {
      const cellAt = (/** @type {string} */ sq) => st.board.cells.find((/** @type {any} */ c) => c.square === sq);
      const path = st.board.paths?.[st.toMove.index] ?? [];
      const on = (/** @type {string} */ sq) => path.findIndex((/** @type {number[]} */ [x, y]) => x === cellAt(sq)?.x && y === cellAt(sq)?.y);
      const a = m.from === "waiting" ? 0 : on(m.from);
      const b = m.to === "home" ? path.length - 1 : on(m.to);
      const ends = [cellAt(m.from), cellAt(m.to)].filter(Boolean).map((/** @type {any} */ c) => [c.x, c.y]);
      const pts = a >= 0 && b >= a ? path.slice(a, b + 1) : ends;
      const sprite = st.board.pieces.find((/** @type {any} */ p) => p.square === m.from)?.sprite ?? hands(st.toMove.index)[0]?.pieces[0]?.sprite;
      if (sprite && pts.length) {
        glide = { sprite, from: m.from, pts, p: 0 };
        const ms = 120 * Math.max(pts.length - 1, 1) + 120;
        await new Promise((done) => {
          const t0 = performance.now();
          const step = (/** @type {number} */ now) => {
            glide.p = Math.min(1, (now - t0) / ms);
            if (glide.p < 1) requestAnimationFrame(step);
            else done(null);
          };
          requestAnimationFrame(step);
        });
      }
    }
    await playEntry(entry);
    glide = null;
  }

  /** A list of entries from Analyse (a line clicked): the Game after them. */
  async function setEntries(/** @type {string[]} */ list) {
    await load(api.replay(key, initial, list), () => (entries = list));
  }

  /** A set-up position (or the start, with null), and the entries after it. */
  async function setUp(/** @type {string|null} */ text, /** @type {string[]} */ list = []) {
    await load(api.replay(key, text, list), () => {
      initial = text;
      entries = list;
      marks = [];
      titles = [];
      array = null;
    });
  }

  export function newGame(/** @type {string} */ variant = key) {
    key = variant;
    initial = null;
    entries = [];
    dead = [];
    marks = [];
    titles = [];
    array = null;
    load(api.newGame(variant).then((g) => ((initial = g.initial), (array = g.array), g.state)));
  }

  async function playEntry(/** @type {string} */ entry) {
    const before = entries;
    await load(api.play(key, initial, before, entry), () => (entries = [...before, entry]));
  }

  async function doThrow() {
    try {
      const r = await api.throwDice(key, initial, entries);
      initial = r.initial;
      entries = [...entries, r.entry];
      part = [];
      st = r.state;
      error = "";
    } catch (e) {
      error = String(/** @type {any} */ (e)?.reason ?? e);
    }
  }

  /** Backgammon: one checker moved; once the dice are used, Rust gives the whole turn's entry. */
  async function step(/** @type {string} */ wire) {
    const next = [...part, wire];
    try {
      const r = await api.step(key, initial, entries, next);
      if (r.entry) entries = [...entries, r.entry];
      part = r.entry ? [] : next;
      st = r.state;
      error = "";
    } catch (e) {
      error = String(/** @type {any} */ (e)?.reason ?? e);
    }
    sel = null;
    choose = [];
  }

  function undo() {
    // In a turn being played checker by checker, Undo takes back the last checker.
    if (part.length) {
      const back = part.slice(0, -1);
      load(api.step(key, initial, entries, back).then((r) => r.state), () => (part = back));
      return;
    }
    // Against an Engine, Undo takes back its reply too.
    const n = opponent === "engine" && !analyse && entries.length > 1 ? 2 : 1;
    entries = entries.slice(0, -n);
    dead = [];
    load(api.replay(key, initial, entries));
  }

  function pick(/** @type {any[]} */ moves) {
    if (st.steps?.length && moves.length) return step(moves[0].wire);
    if (moves.length === 1) playEntry(moves[0].wire);
    else if (moves.length > 1) choose = moves;
  }

  function cell(/** @type {string} */ square) {
    if (!st || st.awaiting !== "move") return;
    if (scoring) {
      if (st.board.pieces.some((/** @type {any} */ p) => p.square === square))
        dead = dead.includes(square) ? dead.filter((d) => d !== square) : [...dead, square];
      return;
    }
    const here = movesTo(st, sel, square);
    if (sel && here.length) return pick(here);
    // A placement (Go): a move with no start.
    const placed = st.moves.filter((/** @type {any} */ m) => !m.from && !m.drop && m.to === square);
    if (placed.length) return pick(placed);
    sel = select(square);
  }

  /** The selection of the piece on `square`, keeping a gate chosen from the tray when it can gate. */
  function select(/** @type {string} */ square) {
    const gated = sel?.gate ? { from: square, gate: sel.gate } : null;
    if (gated && movesOf(st, gated).length) return gated;
    return movesOf(st, { from: square }).length ? { from: square } : null;
  }

  /** Dragging: press on a piece selects it, letting go over a target plays there. */
  function press(/** @type {string} */ square, /** @type {PointerEvent} */ e) {
    if (!st || scoring || !movesOf(st, { from: square }).length) return;
    sel = select(square);
    const up = (/** @type {PointerEvent} */ u) => {
      window.removeEventListener("pointerup", up);
      const el = document.elementFromPoint(u.clientX, u.clientY);
      const to = el instanceof Element ? el.getAttribute("data-square") : null;
      if (to && to !== square) {
        const here = movesTo(st, sel, to);
        if (here.length) pick(here);
      }
    };
    window.addEventListener("pointerup", up);
    e.preventDefault();
  }

  function hand(/** @type {any} */ h, /** @type {any} */ piece) {
    if (!st || st.awaiting !== "move") return;
    if (st.moves.some((/** @type {any} */ m) => m.drop === piece.sprite && !m.from)) sel = { drop: piece.sprite };
    // Seirawan: the piece to gate, chosen before or after the piece that leaves its square.
    else if (gates(st, piece.sprite)) {
      const gate = sel?.gate === piece.sprite ? null : piece.sprite;
      const from = sel?.from;
      if (!gate) sel = from ? { from } : null;
      else sel = from && movesOf(st, { from, gate }).length ? { from, gate } : { gate };
    }
    else if (h.seat === st.toMove?.index && st.moves.some((/** @type {any} */ m) => m.from === "waiting")) sel = { from: "waiting" };
  }

  /** The text for a move that has no square: Pass, Double, Take, Drop, Accept, Resume. */
  // Analyse has no opponent to double or resign to.
  const offered = (/** @type {string} */ wire) => wire === "double" || wire.startsWith("resign");
  let resigning = $state(false);
  /** @type {HTMLButtonElement | undefined} */
  let resignButton = $state();
  // Resigning is to an Engine, on your own turn: against yourself there is no one to resign to.
  const resigns = $derived(
    !analyse && opponent === "engine" && st && st.toMove?.index !== engineSeat ? plainMoves(st).filter((/** @type {any} */ m) => m.wire.startsWith("resign")) : [],
  );
  const plainLabel = (/** @type {any} */ m) => {
    const label = t(`move.${m.notation}`);
    return label.startsWith("move.") ? m.notation : label;
  };
  const hands = (/** @type {number} */ seat) => st?.board.hands.filter((/** @type {any} */ h) => h.seat === seat) ?? [];
  const offs = (/** @type {number} */ seat) => st?.board.off.filter((/** @type {any} */ h) => h.seat === seat) ?? [];
  const homeTarget = $derived(targets.find((x) => x === "home" || x === "off"));
  const pass = $derived(st ? plainMoves(st).find((/** @type {any} */ m) => m.notation === "pass") : null);

  /** Play's keys do what their buttons do, when the button is there to press. */
  function onKey(/** @type {KeyboardEvent} */ e) {
    const action = playKey(e);
    // The wizard, tour cards or a dialog keep their own keys.
    if (!action || guide.wizard || guide.cards.length || document.querySelector("dialog[open]")) return;
    const run = /** @type {Record<string, (() => any) | false>} */ ({
      new: () => newGame(),
      undo: entries.length > 0 && undo,
      flip: () => (flipped = !flipped),
      throw: st?.awaiting === "throw" && doThrow,
      pass: !!pass && (() => playEntry(pass.wire)),
    })[action];
    if (!run) return;
    e.preventDefault();
    run();
    api.keyUsed();
    actionRan(action, true);
  }
</script>

<svelte:window bind:innerWidth onkeydown={onKey} />

<section class="play">
  <header class="bar">
    <Picker value={key} choices={variants.map((/** @type {any} */ v) => ({ value: v.key, label: v.name }))} label={t("play.variant")} onchange={(v) => newGame(v)} />
    <button class="primary" onclick={() => (newGame(), actionRan("new", false))} aria-keyshortcuts="{mod.aria}+N">{t("play.new_game")} <kbd>{mod.label}+N</kbd></button>
    <button onclick={() => (undo(), actionRan("undo", false))} disabled={!entries.length} aria-keyshortcuts="{mod.aria}+Z">{t("play.undo")} <kbd>{mod.label}+Z</kbd></button>
    <button onclick={() => ((flipped = !flipped), actionRan("flip", false))} aria-pressed={flipped} aria-keyshortcuts="F">{t("play.flip")} <kbd>F</kbd></button>
    {#if !analyse && choices.engines.length}
      <Picker value={opponent} choices={[{ value: "self", label: t("play.against_self") }, { value: "engine", label: t("play.against_engine") }]} label={t("play.opponent")} onchange={(v) => (opponent = v)} />
      {#if opponent === "engine"}
        <Picker value={engineKey} choices={choices.engines.map((c) => ({ value: c.key, label: c.name }))} label={t("analyse.engine")} onchange={(v) => (engineKey = v)} />
        <Picker value={engineSeat} choices={choices.sides.map((side, seat) => ({ value: seat, label: t("play.engine_plays", { side }) }))} label={t("play.engine_side")} onchange={(v) => (engineSeat = v)} />
        {#if engineKey !== "bot" && engineKey !== "ur-solved"}
          <Picker value={thinkMs} choices={[100, 1000, 3000, 10000].map((ms) => ({ value: ms, label: t("play.seconds", { n: ms / 1000 }) }))} label={t("play.think_time")} onchange={(v) => (thinkMs = v)} />
        {/if}
        {#if engineKey !== "bot"}
          <label class="skill">{t("play.strength")} <input type="range" min="0" max="20" bind:value={skill} /></label>
        {/if}
      {/if}
    {/if}
    {#if !analyse}
      {#each online.filter((/** @type {any} */ o) => o.family === family.id) as o}
        <button onclick={() => go({ kind: "online", server: o.id, family: family.id })}>{t("online.play_on", { server: o.name })}</button>
      {/each}
    {/if}
    {#if !analyse && choices.more}
      <button class="link" onclick={moreEngines}>{t("engines.get_more")}</button>
    {/if}
  </header>

  {#if st}
    <div class="game" class:long bind:clientHeight={gameH}>
      <div class="board-side" style:max-width={fit}>
        {#snippet tray(/** @type {number} */ seat)}
          {#if hands(seat).length || offs(seat).length}
            <div class="tray" bind:offsetHeight={trayH[seat]}>
              {#each hands(seat) as h}
                {#each h.pieces as p}
                  <button
                    class="hand"
                    class:current={sel?.drop === p.sprite || sel?.gate === p.sprite || (sel?.from === "waiting" && h.seat === st.toMove?.index)}
                    disabled={!p.count}
                    onclick={() => hand(h, p)}
                    aria-label={t("play.in_hand", { piece: t(`piece.${p.sprite}`), count: p.count })}
                  >
                    <svg viewBox="0 0 1 1"><use href="#{p.sprite}" width="1" height="1" /></svg>
                    <span>{p.count}</span>
                  </button>
                {/each}
              {/each}
              {#if family.id !== "backgammon"}
                {#each offs(seat) as h}
                  {#each h.pieces as p}
                    <button
                      class="hand off"
                      class:target={homeTarget && h.seat === st.toMove?.index}
                      onclick={() => homeTarget && pick(movesTo(st, sel, homeTarget))}
                      title={t("play.off")}
                    >
                      <svg viewBox="0 0 1 1"><use href="#{p.sprite}" width="1" height="1" /></svg>
                      <span>{t("play.off")}: {p.count}</span>
                    </button>
                  {/each}
                {/each}
              {/if}
            </div>
          {/if}
        {/snippet}

        {@render tray(flipped ? 0 : 1)}
        <div class="board-wrap" style:max-width={sideways ? `${(70 * (st.board.ranks + 0.16)) / (st.board.files + 0.16)}vh` : null} style:margin-inline={sideways ? "auto" : null}>
          {#if family.id === "backgammon"}
            <BackgammonBoard state={st} {flipped} selected={sel?.from ?? null} {targets} oncell={cell} onpress={press} />
          {:else}
            <Board state={st} family={family.id} {flipped} selected={sel?.from ?? null} {targets} {dead} {glide} {sideways} oncell={cell} onpress={press} />
          {/if}
          {#if st.outcome}
            <div class="banner" role="status">
              <strong>{st.outcome.winner ? t("play.wins", { side: side(st.outcome.winner) }) : t("play.draw")}</strong>
              <span>{st.outcome.result}</span>
              <button class="primary" onclick={() => newGame()}>{t("play.new_game")}</button>
            </div>
          {/if}
        </div>
        {@render tray(flipped ? 1 : 0)}
      </div>

      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <aside class="panel info" tabindex="0" aria-labelledby="moves-title">
        {#if st.toMove && !st.outcome && st.board.opening?.length}
          <p class="turn">{t("play.opening", { side: side(st.toMove), high: st.board.dice[0], low: st.board.dice[1] })}</p>
        {:else if st.toMove && !st.outcome}
          <p class="turn">
            {st.awaiting === "throw" ? t("play.to_throw", { side: side(st.toMove) }) : t("play.to_move", { side: side(st.toMove) })}
          </p>
        {/if}
        {#if array !== null}
          <p class="hint">{t("play.chess960_array", { n: array })}</p>
        {/if}
        {#if st.board.pyramids?.length}
          <UrDice pyramids={st.board.pyramids} roll={st.history.length - (st.awaiting === "move" ? 0 : 1)} />
        {/if}
        {#if st.board.dice.length && family.id !== "backgammon"}
          <p class="dice">{t("play.thrown", { n: st.board.dice.join(" ") })}</p>
        {/if}
        {#if st.passed}
          <p class="dice" role="status">{t("play.no_move", { n: st.passed })}</p>
        {/if}

        <div class="actions">
          {#if st.awaiting === "throw"}
            <button class="primary" onclick={() => (doThrow(), actionRan("throw", false))} aria-keyshortcuts="T">{t("play.throw")} <kbd>T</kbd></button>
          {/if}
          {#each plainMoves(st).filter((/** @type {any} */ m) => !m.wire.startsWith("resign") && (!analyse || !offered(m.wire))) as m}
            {#if m.wire === "dead:"}
              <button onclick={() => playEntry("dead:" + dead.join(","))}>{t("move.dead")}</button>
            {:else if m === pass}
              <button onclick={() => (playEntry(m.wire), actionRan("pass", false))} aria-keyshortcuts="P">{plainLabel(m)} <kbd>P</kbd></button>
            {:else}
              <button onclick={() => playEntry(m.wire)}>{plainLabel(m)}</button>
            {/if}
          {/each}
          {#if resigns.length && !resigning}
            <button bind:this={resignButton} onclick={() => (resigning = true)}>{t("play.resign_menu")}</button>
          {/if}
        </div>
        {#if resigning && resigns.length}
          <div class="choose" role="group" aria-labelledby="{uid}-resign" use:choice={() => resignButton}>
            <p id="{uid}-resign">{t("play.resign_ask")}</p>
            {#each resigns as m}
              <button onclick={() => ((resigning = false), playEntry(m.wire))}>{plainLabel(m)}</button>
            {/each}
            <button onclick={() => (resigning = false)}>{t("common.cancel")}</button>
          </div>
        {/if}
        {#if scoring}
          <p class="hint">{t("play.scoring")}</p>
        {/if}

        {#if choose.length}
          <div class="choose" role="group" aria-labelledby="{uid}-choose" use:choice>
            <p id="{uid}-choose">{t("play.choose")}</p>
            {#each choose as m}
              <button onclick={() => playEntry(m.wire)}>{m.notation}</button>
            {/each}
            <button onclick={() => (choose = [])}>{t("common.cancel")}</button>
          </div>
        {/if}

        {#if family.race && st.awaiting === "move" && !choose.length && !part.length}
          <div class="choose">
            <p>{t("play.legal")}</p>
            {#each st.moves.filter((/** @type {any} */ m) => m.from || m.to) as m}
              <button onclick={() => playEntry(m.wire)}>{m.notation}</button>
            {/each}
          </div>
        {/if}

        {#if thinking}
          <p class="hint" role="status">{t("play.thinking")}</p>
        {/if}
        {#if error}
          <p class="error" role="alert">{error}</p>
        {/if}

        {#if family.id === "chess"}
          <Known game={{ variant: key, initial, entries }} onplay={playEntry} />
        {/if}
        {#if analyse}
          <Analysis {family} onmore={choices.more || analyse ? moreEngines : null} game={{ variant: key, initial, entries }} over={!!st.outcome} onentries={setEntries} onsetup={setUp} bind:marks bind:titles />
        {/if}

        <h2 id="moves-title">{t("play.moves")}</h2>
        <p class="moves">
          {#each groups(st.numbers) as group}
            <span class="group">
              {#each group as i}
                <span class="entry">{#if st.numbers[i]}<span class="no">{st.numbers[i]}</span>{/if}{st.written[i]}{#if marks[i]}<span class="mark" class:bad={marks[i].startsWith("?")} title={titles[i] || null}>{marks[i]}</span>{/if}</span>
              {/each}
            </span>
          {/each}
        </p>
      </aside>
    </div>
  {/if}
</section>

<style>
  .play {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    height: 100%;
    min-height: 0;
  }
  kbd {
    font: inherit;
    font-size: 0.75em;
    margin-inline-start: 0.3rem;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    align-items: center;
  }
  .game {
    display: flex;
    flex: 1 1 auto;
    gap: 1rem;
    align-items: flex-start;
    min-height: 0;
  }
  .board-side {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .board-wrap {
    position: relative;
  }
  .info {
    flex: 0 0 15rem;
    max-height: calc(100vh - 7rem);
    overflow: auto;
  }
  /* A long, low track (Ur, senet) takes the whole width; the panel goes under it. */
  .game.long {
    flex-direction: column;
    align-items: stretch;
  }
  .game.long .board-side {
    flex: none;
  }
  .game.long .info {
    flex: none;
    max-height: none;
  }
  @media (max-width: 760px) {
    /* One column that scrolls: the board takes the width, the panel follows it. */
    .game {
      flex-direction: column;
      flex: none;
    }
    .info {
      flex: none;
      width: 100%;
      box-sizing: border-box;
      max-height: none;
    }
    .board-side {
      flex: none;
      width: 100%;
      max-width: 100%;
    }
  }
  .tray {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    min-height: 2rem;
  }
  .hand {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    padding: 0.1rem 0.35rem;
  }
  .hand svg {
    width: 1.7rem;
    height: 1.7rem;
  }
  .hand.current,
  .hand.target {
    outline: 2px solid var(--board-highlight);
  }
  .banner {
    position: absolute;
    inset: auto 8% 40% 8%;
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    align-items: center;
    justify-content: center;
    padding: 0.8rem;
    background: var(--raised);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: var(--r);
    box-shadow: var(--shadow);
  }
  .turn {
    font-weight: 600;
    margin-top: 0;
  }
  .actions,
  .choose {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0.4rem 0;
  }
  .choose p {
    width: 100%;
    margin: 0;
    color: var(--dim);
  }
  .hint {
    color: var(--dim);
  }
  .error {
    color: var(--red);
  }
  .mark {
    margin-inline-start: 0.15rem;
    font-weight: 700;
    color: var(--dim);
  }
  .mark.bad {
    color: var(--red);
  }
  .skill {
    display: inline-flex;
    gap: 0.3rem;
    align-items: center;
  }
  .moves {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.5rem;
    margin: 0;
    line-height: 1.6;
    font-variant-numeric: tabular-nums;
  }
  .moves .no {
    color: var(--dim);
    margin-inline-end: 0.2rem;
  }
  .moves .entry {
    white-space: nowrap;
  }
  /* A move's number and the moves after it wrap as one. */
  .moves .group {
    display: inline-flex;
    gap: 0.4rem;
  }
  h2 {
    font-size: 1rem;
    margin: 0.8rem 0 0.3rem;
  }
</style>
