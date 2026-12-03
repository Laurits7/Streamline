<script lang="ts">
  // A streak at a glance (D-123): the current run, the best one, and the last four weeks
  // as a chain of days.
  import type { ChainCell, ChainState } from '../habits'
  import { longDate } from '../dates'

  let { cells, current, best, unit = 'day' }: { cells: ChainCell[]; current: number; best: number; unit?: string } = $props()

  const label: Record<ChainState, string> = {
    done: 'done',
    partly: 'partly',
    missed: 'missed',
    skipped: 'skipped',
    open: 'not yet',
    unanswered: 'not answered',
    none: 'nothing due',
  }
  const plural = (n: number) => `${n} ${unit}${n === 1 ? '' : 's'}`
</script>

<div class="streak">
  <div class="nums">
    <span class="now" class:lit={current > 0}>🔥 {current > 0 ? `${plural(current)} in a row` : 'No streak yet'}</span>
    {#if best > 0}<span class="best">Best: {plural(best)}</span>{/if}
  </div>
  <div class="chain" role="img" aria-label="Last {cells.length} days: {cells.filter((c) => c.state === 'done').length} done, {cells.filter((c) => c.state === 'missed').length} missed">
    {#each cells as c (c.date)}<i class="s-{c.state}" title="{longDate(c.date)}: {label[c.state]}"></i>{/each}
  </div>
</div>

<style>
  .streak {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .nums {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 14px;
  }
  .now {
    font-weight: 650;
    color: var(--muted);
  }
  .now.lit {
    color: var(--text);
  }
  .best {
    font-size: 13px;
    color: var(--muted);
  }
  .chain {
    display: grid;
    grid-template-columns: repeat(14, 1fr);
    gap: 4px;
    max-width: 340px;
  }
  .chain i {
    aspect-ratio: 1;
    border-radius: 4px;
    background: var(--surface-3);
  }
  .s-done {
    background: var(--ok) !important;
  }
  .s-partly {
    background: color-mix(in srgb, var(--ok) 45%, var(--surface-2)) !important;
  }
  .s-missed {
    background: var(--danger) !important;
    opacity: 0.75;
  }
  .s-skipped {
    background: var(--faint) !important;
    opacity: 0.5;
  }
  .s-open,
  .s-unanswered {
    box-shadow: inset 0 0 0 1.5px var(--border-strong, var(--faint));
    background: transparent !important;
  }
  .s-none {
    opacity: 0.5;
  }
</style>
