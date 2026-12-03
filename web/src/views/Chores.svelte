<script lang="ts">
  // Chores (D-122): default tasks marked as chores, for a group (wash dishes) or just you
  // (walk the dog). Each one is added now (to today) or on a chosen day; it may repeat,
  // which a routine does (carry on until done, so it can't be skipped).
  import type { TaskTemplate } from '../lib/api/types/TaskTemplate'
  import { choreOwner, choresFor, currentRoutine, type ChoreView } from '../lib/chores'
  import Icon from '../lib/components/Icon.svelte'
  import DefaultTaskEdit from '../lib/components/DefaultTaskEdit.svelte'
  import { dayLabel } from '../lib/dates'
  import { describeSeries } from '../lib/rrule'
  import { store } from '../lib/store.svelte'
  import { toast } from '../lib/toast.svelte'
  import { ui } from '../lib/ui.svelte'

  const VIEW_KEY = 'streamline.choresView'
  function initialView(): ChoreView {
    try {
      const v = localStorage.getItem(VIEW_KEY)
      if (v === 'group' || v === 'personal' || v === 'all') return v
    } catch {
      /* storage blocked */
    }
    return store.myGroups().length ? 'group' : 'personal'
  }
  const startView = initialView()
  let view = $state<ChoreView>(startView)
  function setView(v: ChoreView) {
    view = v
    newFor = defaultFor(v)
    try {
      localStorage.setItem(VIEW_KEY, v)
    } catch {
      /* storage blocked */
    }
  }
  const views: { id: ChoreView; label: string }[] = [
    { id: 'group', label: 'Group' },
    { id: 'personal', label: 'Personal' },
    { id: 'all', label: 'All' },
  ]
  const chores = $derived(choresFor(store.taskTemplates.values(), view))
  const groups = $derived(store.myGroups())

  let newTitle = $state('')
  /** Who a new chore is for: the first group in the Group view, else just you. */
  const defaultFor = (v: ChoreView) => (v === 'group' ? (store.myGroups()[0]?.id ?? '') : '')
  let newFor = $state<string>(defaultFor(startView))
  let editing = $state<string | null>(null)
  let scheduling = $state<string | null>(null)
  let scheduleDay = $state('')

  async function create(e: Event) {
    e.preventDefault()
    const title = newTitle.trim()
    if (!title) return
    const t = await store.saveDefaultTask(null, { title, chore: true, owner_group_id: newFor || null })
    if (t) newTitle = ''
  }
  function addNow(t: TaskTemplate) {
    if (store.createFromDefault(t.id, { day: store.today }).length) toast(`Added “${t.title}” to today`)
  }
  function openSchedule(t: TaskTemplate) {
    scheduling = scheduling === t.id ? null : t.id
    scheduleDay = store.today
  }
  function schedule(e: Event, t: TaskTemplate) {
    e.preventDefault()
    if (!scheduleDay) return
    if (store.createFromDefault(t.id, { day: scheduleDay }).length) toast(`Added “${t.title}” for ${dayLabel(scheduleDay, store.today)}`)
    scheduling = null
  }
  /** The routine repeating a chore, if it's still there. */
  const routineOf = (t: TaskTemplate) => currentRoutine(t.series_id, store.series, store.today)
  function repeat(t: TaskTemplate) {
    const s = routineOf(t)
    if (s) {
      ui.routine = s.id
      return
    }
    ui.routineDraft = {
      title: t.title,
      notes: t.notes,
      checklist: t.checklist,
      estimate_min: t.estimate_min,
      difficulty: t.difficulty,
      project_id: t.project_id,
      place_id: t.place_id,
      owner_group_id: t.project_id ? null : t.owner_group_id,
      task_type_id: t.task_type_id,
      onsaved: (id) => store.saveDefaultTask(t.id, { series_id: id }),
    }
    ui.routine = 'new'
  }
</script>

<header class="head">
  <div>
    <h1>Chores</h1>
    <p class="muted">Things that need doing again and again. Add one now or for a day, or let it repeat. A chore can't be skipped: it stays until it's done.</p>
  </div>
</header>

<div class="tabs" role="tablist" aria-label="Whose chores">
  {#each views as v (v.id)}
    <button role="tab" class="chip" class:on={view === v.id} aria-selected={view === v.id} onclick={() => setView(v.id)}>{v.label}</button>
  {/each}
</div>

{#if chores.length}
  <ul class="list">
    {#each chores as t (t.id)}
      {@const who = choreOwner(t, store.groupName.bind(store))}
      {@const s = routineOf(t)}
      <li class="card chore">
        <div class="top">
          <div class="info">
            <strong class="title">{t.title}</strong>
            <span class="who" class:group={who.group}>
              {#if who.group}<Icon name="users" size={12} />{/if}{who.label}
            </span>
            <span class="muted small">
              {s ? describeSeries(s) : 'Once, when added'}{t.checklist.length ? ` · ${t.checklist.length} step${t.checklist.length === 1 ? '' : 's'}` : ''}
            </span>
          </div>
          <div class="acts">
            <button class="btn small primary" onclick={() => addNow(t)}>Add now</button>
            <button class="btn small" aria-expanded={scheduling === t.id} onclick={() => openSchedule(t)}>Schedule…</button>
            <button class="btn small" onclick={() => repeat(t)} title={s ? 'Edit the routine that repeats it' : 'Make it repeat on a schedule'}>
              <Icon name="repeat" size={14} />{s ? 'Routine' : 'Repeat…'}
            </button>
            <button class="icon-btn" aria-label="Edit {t.title}" aria-expanded={editing === t.id} title="Edit" onclick={() => (editing = editing === t.id ? null : t.id)}>
              <Icon name="edit" size={16} />
            </button>
          </div>
        </div>
        {#if scheduling === t.id}
          <form class="sched" onsubmit={(e) => schedule(e, t)}>
            <label>
              <span class="muted small">On</span>
              <input type="date" bind:value={scheduleDay} min={store.today} required />
            </label>
            <button class="btn small primary" type="submit">Add</button>
            <button class="btn small" type="button" onclick={() => (scheduling = null)}>Cancel</button>
          </form>
        {/if}
        {#if editing === t.id}
          <DefaultTaskEdit {t} />
          <div class="del">
            <button
              class="btn small danger"
              onclick={() => confirm(`Delete the chore “${t.title}”? Tasks made from it${s ? ' and its routine' : ''} stay.`) && store.deleteDefaultTask(t.id)}>Delete chore</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{:else}
  <p class="empty muted">
    {view === 'group' ? 'No chores for a group yet.' : view === 'personal' ? 'No personal chores yet.' : 'No chores yet.'}
    Add one below, e.g. “Wash dishes” for the household or “Walk the dog” for yourself.
  </p>
{/if}

<form class="new card" onsubmit={create}>
  <input type="text" bind:value={newTitle} maxlength="500" placeholder="New chore, e.g. Wash dishes" aria-label="New chore" />
  {#if groups.length}
    <select bind:value={newFor} aria-label="Who it's for">
      <option value="">Personal</option>
      {#each groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
    </select>
  {/if}
  <button class="btn primary" type="submit">Add chore</button>
</form>

<style>
  .head {
    margin-bottom: 12px;
  }
  .tabs {
    display: flex;
    gap: 6px;
    margin-bottom: 12px;
  }
  .list {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chore {
    padding: 10px 12px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    justify-content: space-between;
  }
  .info {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
    flex: 1 1 220px;
  }
  .who {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    border-radius: 999px;
    padding: 1px 7px;
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .who.group {
    border-color: var(--accent);
    color: var(--accent);
  }
  .small {
    font-size: 12px;
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .acts .btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .sched {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin-top: 10px;
    flex-wrap: wrap;
  }
  .sched label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .del {
    display: flex;
    justify-content: flex-end;
    margin-top: 10px;
  }
  .empty {
    margin: 8px 0 16px;
  }
  .new {
    display: flex;
    gap: 8px;
    padding: 10px 12px;
    flex-wrap: wrap;
  }
  .new input {
    flex: 1 1 200px;
    width: auto;
  }
  .new select {
    flex: 0 1 180px;
    width: auto;
  }
</style>
