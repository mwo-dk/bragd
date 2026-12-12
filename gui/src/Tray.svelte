<script>
  // A side's tray beside the board, on Play and Play online: its pieces in hand (shogi drops,
  // Seirawan gates, a race game's waiting pieces) and, where `onoff` is given, the pieces borne off.
  import { t } from "./i18n.svelte.js";
  import { handsOf } from "./board.js";

  /**
   * @type {{ state: any, seat: number, sel: any, onhand: (h: any, piece: any) => void, locked?: boolean,
   *   onoff?: (() => void) | null, target?: boolean, height?: number }}
   */
  let { state, seat, sel, onhand, locked = false, onoff = null, target = false, height = $bindable(0) } = $props();
  const hands = $derived(handsOf(state, seat));
  const offs = $derived(onoff ? state.board.off.filter((/** @type {any} */ h) => h.seat === seat) : []);
</script>

{#if hands.length || offs.length}
  <div class="tray" bind:offsetHeight={height}>
    {#each hands as h}
      {#each h.pieces as p}
        <button
          class="hand"
          class:current={sel?.drop === p.sprite || sel?.gate === p.sprite || (sel?.from === "waiting" && h.seat === state.toMove?.index)}
          disabled={!p.count || locked}
          onclick={() => onhand(h, p)}
          aria-label={t("play.in_hand", { piece: t(`piece.${p.sprite}`), count: p.count })}
        >
          <svg viewBox="0 0 1 1"><use href="#{p.sprite}" width="1" height="1" /></svg>
          <span>{p.count}</span>
        </button>
      {/each}
    {/each}
    {#each offs as h}
      {#each h.pieces as p}
        <button class="hand off" class:target onclick={onoff} title={t("play.off")}>
          <svg viewBox="0 0 1 1"><use href="#{p.sprite}" width="1" height="1" /></svg>
          <span>{t("play.off")}: {p.count}</span>
        </button>
      {/each}
    {/each}
  </div>
{/if}

<style>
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
</style>
