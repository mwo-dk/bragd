<script>
  // Learn to play: a Family's tutorial, one step at a time. Rust gives each step's board and
  // goal, and judges every try with the Family's rules; this page only passes the clicks on and
  // shows what Rust said.
  import * as api from "./api.js";
  import { t } from "./i18n.svelte.js";
  import Board from "./Board.svelte";
  import BackgammonBoard from "./BackgammonBoard.svelte";
  import Tray from "./Tray.svelte";
  import { holding, movesOf, plainMoves } from "./board.js";
  import { choice } from "./choice.js";

  /** @type {{ family: any }} */
  let { family } = $props();
  const uid = $props.id();

  /** @type {any[] | null} */
  let steps = $state(null);
  let at = $state(0);
  /** The board shown: the step's, or after a try. @type {any} */
  let st = $state(null);
  /** A square, a piece dropped from hand, or a Seirawan piece to gate (with its square once chosen). @type {{from?: string, drop?: string, gate?: string} | null} */
  let sel = $state(null);
  /** Backgammon: the checkers moved so far this turn. @type {string[]} */
  let part = $state([]);
  /** @type {any[]} */
  let choose = $state([]);
  /** What Rust said of the last try. @type {{kind: string, text: string} | null} */
  let said = $state(/** @type {{kind: string, text: string} | null} */ (null));
  let error = $state("");

  $effect(() => {
    const id = family.id;
    steps = null;
    api.learnSteps(id).then((s) => {
      steps = s;
      const next = s.findIndex((/** @type {any} */ x) => !x.done);
      show(next < 0 ? 0 : next);
    });
  });

  /** @type {any} */
  const step = $derived(steps?.[at]);
  const right = $derived(said?.kind === "right");
  const flipped = $derived(!!step && step.state.toMove?.index === 1 && family.id !== "go");
  const targets = $derived(st ? [...new Set(movesOf(st, sel).map((m) => m.to).filter(Boolean))] : []);

  /** Where the list `s` is in starts: steps first, then puzzles. */
  const first = (/** @type {any} */ s) => (s.puzzle ? (steps?.findIndex((/** @type {any} */ x) => x.puzzle) ?? 0) : 0);

  function show(/** @type {number} */ i) {
    at = i;
    st = steps?.[i]?.state ?? null;
    sel = null;
    part = [];
    choose = [];
    said = null;
  }

  /** Sends a try to Rust and shows its answer. */
  async function attempt(/** @type {{from?: string|null, to?: string|null, drop?: string|null, gate?: string|null, wire?: string|null}} */ x) {
    if (!step) return;
    try {
      const a = await api.learnTry(step.key, { from: x.from ?? null, to: x.to ?? null, drop: x.drop ?? x.gate ?? null, wire: x.wire ?? null, part });
      const v = a.verdict;
      sel = null;
      choose = [];
      if (v.kind === "reselect") return void (sel = { from: x.to ?? undefined });
      if (v.kind === "choose") return void (choose = v.moves);
      if (v.kind === "part") return void ((part = v.part), (st = v.state));
      if (v.kind === "right") {
        st = v.state;
        if (steps) steps[at].done = true;
      } else if (part.length) {
        // A turn that misses starts over from the step's board.
        part = [];
        st = step.state;
      }
      said = { kind: v.kind, text: a.text };
      error = "";
    } catch (e) {
      error = String(/** @type {any} */ (e)?.reason ?? e);
    }
  }

  function cell(/** @type {string} */ square) {
    if (!st || right) return;
    if (sel && sel.from === square && !sel.drop) return void (sel = null);
    // A Seirawan piece chosen in the tray: the square clicked is the piece it gates behind.
    if (sel?.gate && !sel.from) return void (sel = { from: square, gate: sel.gate });
    if (sel) return attempt({ ...sel, to: square });
    if (st.board.pieces.some((/** @type {any} */ p) => p.square === square)) return void (sel = { from: square });
    // A placement (go): a move with no start.
    if (st.moves.some((/** @type {any} */ m) => !m.from && !m.drop)) attempt({ to: square });
  }

  function hand(/** @type {any} */ h, /** @type {any} */ piece) {
    if (!right) sel = holding(st, sel, h, piece);
  }

  // Moves off the board that a step can ask for (pass); not resigning or doubling.
  const buttons = $derived(st ? plainMoves(st).filter((/** @type {any} */ m) => m.kind === "plain") : []);
  const homeTarget = $derived(targets.find((x) => x === "home" || x === "off"));
</script>

<section class="learn">
  <h1>{family.name}: {t("learn.title")}</h1>
  <p class="hint">{t("learn.intro")}</p>
  {#if steps && !steps.length}
    <p>{t("learn.none")}</p>
  {:else if steps && step && st}
    <div class="layout">
      <div class="board-side">
        {#snippet tray(/** @type {number} */ seat)}
          <Tray state={st} {seat} {sel} onhand={hand} onoff={homeTarget ? () => attempt({ ...sel, to: homeTarget }) : null} target={!!homeTarget} locked={right} />
        {/snippet}
        {@render tray(flipped ? 0 : 1)}
        {#if family.id === "backgammon"}
          <BackgammonBoard state={st} {flipped} selected={sel?.from ?? null} {targets} oncell={cell} />
        {:else}
          <Board state={st} family={family.id} {flipped} selected={sel?.from ?? null} {targets} oncell={cell} />
        {/if}
        {@render tray(flipped ? 1 : 0)}
      </div>

      <aside class="panel">
        <p class="count">{t(step.puzzle ? "learn.puzzle_of" : "learn.step_of", { n: at + 1 - first(step), total: steps.filter((/** @type {any} */ s) => s.puzzle === step.puzzle).length })}{#if family.variants.length > 1}{" · "}{step.variantName}{/if}</p>
        <p class="goal">{step.goal}</p>
        {#if st.board.dice.length && family.id !== "backgammon"}
          <p class="count">{t("play.thrown", { n: st.board.dice.join(" ") })}</p>
        {/if}

        {#if !right && buttons.length}
          <div class="actions">
            {#each buttons as m}
              <button onclick={() => attempt({ wire: m.wire })}>{t(m.key)}</button>
            {/each}
          </div>
        {/if}

        {#if choose.length}
          <div class="choose" role="group" aria-labelledby="{uid}-choose" use:choice>
            <p id="{uid}-choose">{t("play.choose")}</p>
            {#each choose as m}
              <button onclick={() => attempt({ wire: m.wire })}>{m.notation}</button>
            {/each}
            <button onclick={() => (choose = [])}>{t("common.cancel")}</button>
          </div>
        {/if}

        <div role="status">
          {#if said}
            <p class:good={right} class:bad={said.kind === "illegal"}>
              <strong>{said.kind === "right" ? t("learn.right") : said.kind === "illegal" ? t("learn.illegal") : ""}</strong>
              {said.text}
            </p>
          {/if}
          {#if right && steps.every((/** @type {any} */ s) => s.done) && at === steps.length - 1}
            <p>{t("learn.all_done")}</p>
          {/if}
        </div>
        {#if error}
          <p class="bad" role="alert">{error}</p>
        {/if}

        <div class="actions">
          {#if right && at < steps.length - 1}
            <button class="primary" onclick={() => show(at + 1)}>{t("learn.next")}</button>
          {/if}
          {#if said || part.length}
            <button onclick={() => show(at)}>{t("learn.again")}</button>
          {/if}
        </div>

        {#snippet list(/** @type {string} */ id, /** @type {string} */ title, /** @type {boolean} */ puzzles)}
          {#if steps?.some((/** @type {any} */ s) => s.puzzle === puzzles)}
            <h2 id="{uid}-{id}">{title}</h2>
            <ol class="steps" aria-labelledby="{uid}-{id}">
              {#each steps as s, i}
                {#if s.puzzle === puzzles}
                  <li>
                    <button class:done={s.done} aria-current={i === at ? "step" : undefined} aria-label="{i + 1 - first(s)}. {s.goal}{s.done ? ` (${t("learn.done")})` : ""}" title={s.goal} onclick={() => show(i)}>
                      {i + 1 - first(s)}{#if s.done}<span aria-hidden="true">✓</span>{/if}
                    </button>
                  </li>
                {/if}
              {/each}
            </ol>
          {/if}
        {/snippet}
        {@render list("steps", t("learn.steps"), false)}
        {@render list("puzzles", t("learn.puzzles"), true)}
      </aside>
    </div>
  {/if}
</section>

<style>
  .learn {
    max-width: 64rem;
  }
  .layout {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
  }
  .board-side {
    flex: 1 1 auto;
    min-width: 0;
    max-width: min(34rem, calc(100vh - 12rem));
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .panel {
    flex: 0 0 18rem;
  }
  @media (max-width: 760px) {
    .layout {
      flex-direction: column;
    }
    .board-side,
    .panel {
      flex: none;
      width: 100%;
      max-width: 100%;
      box-sizing: border-box;
    }
  }
  .count,
  .hint {
    color: var(--dim);
    margin-top: 0;
  }
  .goal {
    font-weight: 600;
  }
  .good {
    color: var(--accent);
  }
  .bad {
    color: var(--red);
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
  h2 {
    font-size: 1rem;
    margin: 0.8rem 0 0.3rem;
  }
  .steps {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .steps button {
    min-width: 2.4rem;
    font-variant-numeric: tabular-nums;
  }
  .steps button.done {
    color: var(--accent);
  }
  .steps button[aria-current] {
    font-weight: 700;
    border-color: var(--accent);
  }
</style>
