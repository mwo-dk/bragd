<script>
  // One Helper job as a line: what it does, how far, and what it did. It asks again every second
  // until the job has ended. Used wherever a button starts a job.
  import * as k from "./knowledge.js";
  import { poll } from "./poll.js";
  import { t } from "./i18n.svelte.js";

  /** @type {{ id: number, ondone?: (job: any) => void }} */
  let { id, ondone } = $props();
  /** @type {any} */
  let job = $state(null);
  let error = $state("");

  $effect(() => {
    const want = id;
    const stop = poll(
      async () => {
        try {
          const s = await k.helperStatus();
          job = s.jobs.find((/** @type {any} */ j) => j.id === want) ?? null;
          error = s.error;
          if (job && !job.live) (stop(), ondone?.(job));
        } catch (e) {
          error = k.why(e);
        }
      },
      1000,
      0,
    );
    return stop;
  });
</script>

<div class="job" role="status">
  {#if job}
    <div class="head">
      <span>{job.what}: {job.statusText}</span>
      {#if job.live}<button onclick={() => k.jobCancel(job.id)}>{t("common.cancel")}</button>{/if}
    </div>
    {#if job.live}
      <progress max="1" value={job.progress ?? undefined}></progress>
      <small>{job.count}</small>
    {/if}
    {#if job.report}<p class:short={job.short}>{job.report}</p>{/if}
    {#if job.error}<p class="error">{job.error}</p>{/if}
  {:else if error}
    <p class="error">{error}</p>
  {:else}
    <small>{t("job.waiting")}</small>
  {/if}
</div>

<style>
  .job {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.4rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    margin: 0.4rem 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
  }
  progress {
    width: 100%;
  }
  p {
    margin: 0;
  }
  .short {
    white-space: pre-line;
    overflow-wrap: anywhere;
    padding: 0.4rem 0.6rem;
    border-inline-start: 3px solid var(--red);
    background: var(--alt);
  }
  small {
    color: var(--dim);
  }
  .error {
    color: var(--red);
  }
</style>
