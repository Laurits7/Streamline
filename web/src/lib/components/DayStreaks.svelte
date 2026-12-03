<script lang="ts">
  // The two day streaks (D-124) with their four-week chains: planned the next day ahead,
  // and everything planned done (days with nothing planned don't count).
  import { dayStreaks } from '../dayStreaks.svelte'
  import { routineChain } from '../habits'
  import { store } from '../store.svelte'
  import StreakChain from './StreakChain.svelte'

  dayStreaks.use()
  const ds = $derived(dayStreaks.value)
</script>

{#if ds}
  <div class="day-streaks">
    <div>
      <h3>Planned the next day</h3>
      <p class="muted small">A day counts when the next one was planned before it began.</p>
      <StreakChain cells={routineChain(ds.planned_ahead.chain, store.today)} current={ds.planned_ahead.current} best={ds.planned_ahead.best} />
    </div>
    <div>
      <h3>Everything done</h3>
      <p class="muted small">A day counts when every task planned for it was done. Days with nothing planned don't count either way.</p>
      <StreakChain cells={routineChain(ds.all_done.chain, store.today)} current={ds.all_done.current} best={ds.all_done.best} />
    </div>
  </div>
{/if}

<style>
  .day-streaks {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 16px;
  }
  .day-streaks > div {
    display: flex;
    flex-direction: column;
  }
  .day-streaks > div > :global(:last-child) {
    margin-top: auto;
  }
  h3 {
    margin: 0 0 2px;
    font-size: 14px;
  }
  .small {
    font-size: 12px;
    margin: 0 0 8px;
  }
</style>
