<script lang="ts">
  // Editing a default task or chore (D-71, D-86, D-122): title, steps, kinds, estimate,
  // project, who it's for, and whether it's a chore. Each change saves.
  import type { TaskTemplate } from '../api/types/TaskTemplate'
  import type { TemplateKind } from '../api/types/TemplateKind'
  import { fmtMinutes } from '../dates'
  import { store } from '../store.svelte'
  import { ulid } from '../ulid'
  import Checklist from './Checklist.svelte'
  import Icon from './Icon.svelte'

  let { t }: { t: TaskTemplate } = $props()
  const projects = $derived(store.projectTree())
  const save = (t: TaskTemplate, patch: Partial<TaskTemplate>) => store.saveDefaultTask(t.id, patch)
  let newKind = $state('')
  const setKinds = (t: TaskTemplate, kinds: TemplateKind[]) => save(t, { kinds })
  const setKind = (t: TaskTemplate, id: string, patch: Partial<TemplateKind>) =>
    setKinds(t, t.kinds.map((k) => (k.id === id ? { ...k, ...patch } : k)))
  function addKind(e: Event, t: TaskTemplate) {
    e.preventDefault()
    const name = newKind.trim()
    if (!name || t.kinds.length >= 20) return
    setKinds(t, [...t.kinds, { id: ulid(), name, checklist: [] }])
    newKind = ''
  }
</script>

  <div class="edit">
    <label>
      <span>Title</span>
      <input type="text" value={t.title} maxlength="500" onchange={(e) => save(t, { title: (e.currentTarget as HTMLInputElement).value })} />
    </label>
    <div>
      <span class="lbl">Checklist</span>
      <Checklist items={t.checklist} onchange={(checklist) => save(t, { checklist })} tickable={false} />
    </div>
    <div>
      <span class="lbl">Kinds</span>
      <p class="muted small hint">
        Optional, e.g. linen and colours for laundry, or bio and paper for garbage. When adding it you pick the kinds
        needed that time, and each becomes its own task (“{t.title}: linen”) with the steps above, or its own.
      </p>
      {#each t.kinds as k, i (k.id)}
        <div class="kind">
          <div class="line">
            <input
              type="text"
              value={k.name}
              maxlength="80"
              aria-label="Kind {i + 1}"
              onchange={(e) => {
                const name = (e.currentTarget as HTMLInputElement).value.trim()
                if (name) setKind(t, k.id, { name })
                else setKinds(t, t.kinds.filter((x) => x.id !== k.id))
              }} />
            <button class="icon-btn" aria-label="Remove {k.name}" onclick={() => setKinds(t, t.kinds.filter((x) => x.id !== k.id))}><Icon name="x" size={14} /></button>
          </div>
          <details open={k.checklist.length > 0}>
            <summary class="muted small">{k.checklist.length ? `Own steps (${k.checklist.length})` : 'Uses the steps above · add its own'}</summary>
            <Checklist items={k.checklist} onchange={(checklist) => setKind(t, k.id, { checklist })} tickable={false} label="Steps of {k.name}" />
          </details>
        </div>
      {/each}
      {#if t.kinds.length < 20}
        <form class="row" onsubmit={(e) => addKind(e, t)}>
          <input type="text" bind:value={newKind} maxlength="80" placeholder="Add a kind, e.g. Linen" aria-label="New kind" />
          <button class="btn small" type="submit">Add</button>
        </form>
      {/if}
    </div>
    <div class="grid">
      <label>
        <span>Estimate</span>
        <select value={t.estimate_min ?? ''} onchange={(e) => { const v = (e.currentTarget as HTMLSelectElement).value; save(t, { estimate_min: v ? Number(v) : null }) }}>
          <option value="">None</option>
          {#each [5, 10, 15, 20, 30, 45, 60, 90, 120] as m (m)}<option value={m}>{fmtMinutes(m)}</option>{/each}
        </select>
      </label>
      <label>
        <span>Project</span>
        <select value={t.project_id ?? ''} onchange={(e) => save(t, { project_id: (e.currentTarget as HTMLSelectElement).value || null })}>
          <option value="">Where it's added</option>
          {#each projects as p (p.project.id)}<option value={p.project.id}>{'  '.repeat(p.depth)}{p.project.name}</option>{/each}
        </select>
      </label>
      {#if store.myGroups().length}
        <label>
          <span>Shared with</span>
          <select value={t.owner_group_id ?? ''} onchange={(e) => save(t, { owner_group_id: (e.currentTarget as HTMLSelectElement).value || null })}>
            <option value="">Just me</option>
            {#each store.myGroups() as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
          </select>
        </label>
      {/if}
    </div>
    <label class="check" title="Chores are listed on the Chores page and marked in “Add a task…”. A chore can't be skipped.">
      <input type="checkbox" checked={t.chore} onchange={(e) => save(t, { chore: (e.currentTarget as HTMLInputElement).checked })} />
      <span>A chore (listed on the Chores page)</span>
    </label>
    <label>
      <span>Notes</span>
      <textarea rows="2" value={t.notes} onchange={(e) => save(t, { notes: (e.currentTarget as HTMLTextAreaElement).value })}></textarea>
    </label>
  </div>

<style>
  .edit {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 10px;
  }
  label,
  .grid > label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  label span,
  .lbl {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 10px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
  }
  .hint {
    margin: 2px 0 6px;
  }
  .kind {
    border-left: 2px solid var(--border);
    padding: 2px 0 6px 10px;
    margin-bottom: 6px;
  }
  .kind .line input {
    flex: 1;
  }
  .kind summary {
    cursor: pointer;
    margin: 4px 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    justify-content: space-between;
  }
  .small {
    font-size: 12px;
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  .check span {
    font-size: inherit;
    font-weight: normal;
    color: inherit;
  }
</style>
