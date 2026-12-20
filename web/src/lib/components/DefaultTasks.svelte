<script lang="ts">
  // Settings → Default tasks (D-71): ready-made tasks with a checklist, added in two taps
  // from any "Add a task…" field. Kinds (D-86): Laundry → linen, colours; adding picks
  // kinds and makes one task per kind, with the kind's own steps or the ones above.
  import { fmtMinutes } from '../dates'
  import { store } from '../store.svelte'
  import DefaultTaskEdit from './DefaultTaskEdit.svelte'
  import Icon from './Icon.svelte'

  let open = $state<string | null>(null)
  let newTitle = $state('')
  async function create(e: Event) {
    e.preventDefault()
    const title = newTitle.trim()
    if (!title) return
    const t = await store.saveDefaultTask(null, { title })
    if (t) {
      newTitle = ''
      open = t.id
    }
  }
</script>

{#each store.defaultTasks() as t (t.id)}
  <div class="group card">
    <div class="line top">
      <button class="name" aria-expanded={open === t.id} onclick={() => (open = open === t.id ? null : t.id)}>
        <Icon name={open === t.id ? 'left' : 'right'} size={14} />
        <strong>{t.title}</strong>
        <span class="muted small">
          {t.checklist.length ? `${t.checklist.length} step${t.checklist.length === 1 ? '' : 's'}` : 'no steps'}{t.kinds.length ? ` · ${t.kinds.length} kind${t.kinds.length === 1 ? '' : 's'}` : ''}{t.estimate_min ? ` · ${fmtMinutes(t.estimate_min)}` : ''}{t.owner_group_id ? ` · ${store.groupName(t.owner_group_id)}` : ''}{t.chore ? ' · chore' : ''}
        </span>
      </button>
      <button class="btn small danger" onclick={() => confirm(`Delete the default task “${t.title}”? Tasks made from it stay.`) && store.deleteDefaultTask(t.id)}>Delete</button>
    </div>
    {#if open === t.id}
      <DefaultTaskEdit {t} />
    {/if}
  </div>
{/each}
<form class="row" onsubmit={create}>
  <input type="text" bind:value={newTitle} placeholder="New default task, e.g. Do laundry" />
  <button class="btn" type="submit">Create</button>
</form>

<style>
  .group {
    padding: 10px 12px;
    margin-bottom: 10px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    justify-content: space-between;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
    text-align: left;
    flex-wrap: wrap;
  }
  .small {
    font-size: 12px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
  }
</style>
