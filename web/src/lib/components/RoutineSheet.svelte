<script lang="ts">
  import StreakChain from './StreakChain.svelte'
  import { routineChain } from '../habits'
  import { isChore, routineStats } from '../routineStats.svelte'
  import type { ChecklistItem } from '../api/types/ChecklistItem'
  import Checklist from './Checklist.svelte'
  // Create or edit a routine (SPEC §6.3). Edits apply "from a date on"; earlier
  // occurrences keep their history. Editing one occurrence happens in the task sheet.
  import { untrack } from 'svelte'
  import { fmtMinutes } from '../dates'
  import { DAY_NAMES, DAYS, describeSeries, fromDays, fromRule, presetDays, toRule, type Preset } from '../rrule'
  import { store } from '../store.svelte'
  import { ui } from '../ui.svelte'
  import Icon from './Icon.svelte'
  import Sheet from './Sheet.svelte'
  import GoalLinks from './GoalLinks.svelte'
  import AssignPicker from './AssignPicker.svelte'

  let { id }: { id: string } = $props()
  const existing = untrack(() => (id === 'new' ? null : (store.series.get(id) ?? null)))
  // A chore being repeated (D-122) fills in a new routine.
  const draft = untrack(() => (id === 'new' ? ui.routineDraft : null))
  routineStats.use()
  const streak = $derived(existing ? routineStats.byId[existing.id] : undefined)

  type Mode = 'repeat' | 'anchored' | 'flexible'
  let title = $state(existing?.title ?? draft?.title ?? '')
  let notes = $state(existing?.notes ?? draft?.notes ?? '')
  let mode = $state<Mode>((existing?.mode as Mode) ?? 'repeat')
  let preset = $state<Preset>(fromRule(existing?.rrule ?? 'FREQ=DAILY'))
  let startTime = $state(existing?.start_time ?? '08:00')
  let duration = $state<number | null>(existing?.duration_min ?? null)
  let times = $state(existing?.times_per_window ?? 2)
  let window = $state<'week' | 'month'>((existing?.window as 'week' | 'month') ?? 'week')
  let projectId = $state(existing?.project_id ?? draft?.project_id ?? '')
  let placeId = $state(existing?.place_id ?? draft?.place_id ?? '')
  let groupId = $state(existing?.owner_group_id ?? draft?.owner_group_id ?? '')
  let assignee = $state(existing?.assignee_user_id ?? '')
  let rotation = $state<string[]>(existing ? [...existing.rotation_user_ids] : [])
  // A shared routine (through its project, or on its own) can go to someone (D-116).
  const sharedWith = $derived(projectId ? (store.projects.get(projectId)?.owner_group_id ?? '') : (existing?.owner_group_id ?? groupId))
  let workflowId = $state(existing?.workflow_template_id ?? '')
  let variantIds = $state<string[]>(existing ? [...existing.workflow_variant_ids] : [])
  const workflow = $derived(workflowId ? store.workflows.get(workflowId) : null)
  let typeId = $state(existing?.task_type_id ?? draft?.task_type_id ?? '')
  let estimate = $state<number | null>(existing?.estimate_min ?? draft?.estimate_min ?? null)
  let checklist = $state<ChecklistItem[]>((existing?.checklist ?? draft?.checklist ?? []).map((i) => ({ ...i, done: false })))
  let difficulty = $state<number | null>(existing?.difficulty ?? draft?.difficulty ?? null)
  let dtstart = $state(existing?.dtstart ?? store.today)
  let until = $state(existing?.until ?? '')
  let from = $state(store.today)
  let saving = $state(false)

  const defaultType: Record<Mode, string> = { repeat: 'tt_carry_on', anchored: 'tt_expires', flexible: 'tt_window' }
  const effectiveType = $derived(typeId || defaultType[mode])
  const types = $derived([...store.taskTypes.values()].sort((a, b) => typeOrder(a.id) - typeOrder(b.id)))
  const projects = $derived(store.projectTree())
  const rule = $derived(toRule(preset))
  const summary = $derived(
    describeSeries({ mode, rrule: rule, start_time: startTime, times_per_window: times, window }),
  )

  // Which days, straight away (D-109); the other schedules under "More options".
  const days = $derived(presetDays(preset))
  let more = $state(presetDays(untrack(() => preset)) === null)
  const presetKinds: { kind: Preset['kind']; label: string }[] = [
    { kind: 'daily', label: 'Certain days' },
    { kind: 'interval', label: 'Every N days' },
    { kind: 'monthly', label: 'Monthly' },
    { kind: 'yearly', label: 'Yearly' },
    { kind: 'custom', label: 'Custom rule' },
  ]
  function choose(kind: Preset['kind']) {
    const today = new Date(store.today + 'T00:00:00Z')
    preset =
      kind === 'weekly'
        ? { kind, days: preset.kind === 'weekly' ? preset.days : ['MO'] }
        : kind === 'interval'
          ? { kind, n: 2 }
          : kind === 'monthly'
            ? { kind, day: today.getUTCDate() }
            : kind === 'yearly'
              ? { kind, month: today.getUTCMonth() + 1, day: today.getUTCDate() }
              : kind === 'custom'
                ? { kind, rule }
                : { kind }
  }
  function toggleDay(d: string) {
    if (!days) return
    const next = days.includes(d) ? days.filter((x) => x !== d) : [...days, d]
    preset = fromDays(next.length ? next : [d])
  }
  // The task types read as what happens when it's not done (D-109).
  const typeLabel: Record<string, string> = {
    tt_expires: 'Routine: missed if not done',
    tt_carry_on: 'Chore: carries on until done',
  }
  const typeOrder = (id: string) => (id === 'tt_expires' ? 0 : id === 'tt_carry_on' ? 1 : 2)

  const close = () => {
    ui.routine = null
    ui.routineDraft = null
  }

  async function save() {
    if (!title.trim()) return
    saving = true
    const body = {
      title: title.trim(),
      notes,
      mode,
      rrule: mode === 'flexible' ? null : rule,
      start_time: mode === 'anchored' ? startTime : null,
      duration_min: mode === 'anchored' ? duration : null,
      times_per_window: mode === 'flexible' ? times : null,
      window: mode === 'flexible' ? window : null,
      project_id: projectId || null,
      place_id: placeId || null,
      ...(existing ? {} : { owner_group_id: projectId ? null : groupId || null }),
      workflow_template_id: workflowId || null,
      workflow_variant_ids: workflowId ? variantIds : [],
      task_type_id: effectiveType,
      estimate_min: estimate,
      difficulty,
      checklist: workflowId ? [] : checklist,
      until: until || null,
      assignee_user_id: sharedWith && !rotation.length ? assignee || null : null,
      rotation_user_ids: sharedWith ? rotation : [],
    }
    const ok = existing
      ? await store.updateSeries(existing.id, { ...body, from })
      : await store.createSeries({ ...body, dtstart })
    saving = false
    if (ok && !existing) draft?.onsaved?.(ok.id)
    if (ok) close()
  }
  function end() {
    if (existing && confirm(`End “${existing.title}”? Upcoming occurrences are removed; what's done stays in the history.`)) {
      store.endSeries(existing.id)
      close()
    }
  }
</script>

<Sheet title={existing ? 'Edit routine' : 'New routine'} onclose={close}>
  <input class="title-input" type="text" bind:value={title} placeholder="e.g. Water the plants" aria-label="Title" />

  {#if existing && !isChore(existing) && streak}
    <section class="streak-box">
      <StreakChain
        cells={existing.mode === 'flexible' ? [] : routineChain(streak.chain, store.today)}
        current={streak.streak}
        best={streak.best_streak}
        unit={existing.mode === 'flexible' ? (existing.window ?? 'week') : 'time'} />
    </section>
  {/if}

  <section>
    <h3>How often</h3>
    <div class="modes">
      <button class="mode" class:on={mode === 'repeat'} onclick={() => (mode = 'repeat')}>
        <strong>On a schedule</strong><span>Due on certain days (pay rent, bins out)</span>
      </button>
      <button class="mode" class:on={mode === 'anchored'} onclick={() => (mode = 'anchored')}>
        <strong>At a fixed time</strong><span>Every morning at 7:00 (vitamins)</span>
      </button>
      <button class="mode" class:on={mode === 'flexible'} onclick={() => (mode = 'flexible')}>
        <strong>N times a week/month</strong><span>Any day (laundry twice a week)</span>
      </button>
    </div>
  </section>

  {#if mode === 'flexible'}
    <section class="row">
      <input class="num" type="number" min="1" max="31" bind:value={times} aria-label="How many times" />
      <span>times per</span>
      <div class="chips">
        <button class="chip" class:on={window === 'week'} onclick={() => (window = 'week')}>week</button>
        <button class="chip" class:on={window === 'month'} onclick={() => (window = 'month')}>month</button>
      </div>
    </section>
  {:else}
    <section>
      {#if days}
        <div class="chips days" role="group" aria-label="Days">
          {#each DAYS as d (d)}
            <button class="chip" class:on={days.includes(d)} aria-pressed={days.includes(d)} onclick={() => toggleDay(d)}>{DAY_NAMES[d]}</button>
          {/each}
        </div>
      {/if}
      {#if more}
        <div class="chips more">
          {#each presetKinds as p (p.kind)}
            <button class="chip" class:on={p.kind === 'daily' ? !!days : preset.kind === p.kind} onclick={() => choose(p.kind)}>{p.label}</button>
          {/each}
        </div>
      {:else}
        <button class="link more-toggle" onclick={() => (more = true)}>More options (every N days, monthly…)</button>
      {/if}
      {#if preset.kind === 'interval'}
        <div class="row">Every <input class="num" type="number" min="2" max="365" value={preset.n} onchange={(e) => (preset = { kind: 'interval', n: Number((e.currentTarget as HTMLInputElement).value) })} /> days</div>
      {:else if preset.kind === 'monthly'}
        <div class="row">
          On day
          <select value={preset.day} onchange={(e) => (preset = { kind: 'monthly', day: Number((e.currentTarget as HTMLSelectElement).value) })}>
            {#each Array.from({ length: 31 }, (_, i) => i + 1) as n (n)}<option value={n}>{n}</option>{/each}
            <option value={-1}>last day</option>
          </select>
        </div>
      {:else if preset.kind === 'yearly'}
        <div class="row">
          On
          <input
            type="date"
            value={`2026-${String(preset.month).padStart(2, '0')}-${String(preset.day).padStart(2, '0')}`}
            onchange={(e) => {
              const v = (e.currentTarget as HTMLInputElement).value
              if (v) preset = { kind: 'yearly', month: Number(v.slice(5, 7)), day: Number(v.slice(8, 10)) }
            }} />
        </div>
      {:else if preset.kind === 'custom'}
        <input type="text" value={preset.rule} placeholder="FREQ=MONTHLY;BYDAY=-1FR" onchange={(e) => (preset = { kind: 'custom', rule: (e.currentTarget as HTMLInputElement).value })} aria-label="RRULE" />
        <p class="muted help">An iCalendar RRULE, e.g. <code>FREQ=MONTHLY;BYDAY=-1FR</code> (last Friday of the month).</p>
      {/if}
    </section>
    {#if mode === 'anchored'}
      <section class="grid2">
        <label><span>Time</span><input type="time" bind:value={startTime} /></label>
        <label>
          <span>Duration</span>
          <select bind:value={duration}>
            <option value={null}>Use estimate</option>
            {#each [5, 10, 15, 30, 45, 60, 90, 120] as m (m)}<option value={m}>{fmtMinutes(m)}</option>{/each}
          </select>
        </label>
      </section>
    {/if}
  {/if}
  <p class="summary"><Icon name="repeat" size={14} /> {summary}</p>

  <section class="grid2">
    {#if existing}
      <label><span>Changes apply from</span><input type="date" bind:value={from} min={store.today} /></label>
    {:else}
      <label><span>Starts</span><input type="date" bind:value={dtstart} /></label>
    {/if}
    <label><span>Ends (optional)</span><input type="date" bind:value={until} /></label>
  </section>
  {#if existing}<p class="muted help">Past occurrences keep their history. To change just one day, open that day's task instead.</p>{/if}

  <section>
    <h3>Project</h3>
    <select bind:value={projectId}>
      <option value="">Inbox</option>
      {#each projects as { project: p, depth } (p.id)}<option value={p.id}>{'   '.repeat(depth)}{p.name}</option>{/each}
    </select>
  </section>

  {#if existing && store.goals.size}
    <section>
      <h3>Goals</h3>
      <GoalLinks kind="series" id={existing.id} />
      <p class="muted help">Counts towards a goal with its share of done runs over the last four weeks (skipped ones don't count).</p>
    </section>
  {/if}

  {#if !existing && !projectId && store.myGroups().length}
    <section>
      <h3>Shared with</h3>
      <select bind:value={groupId}>
        <option value="">Just me</option>
        {#each store.myGroups() as g (g.id)}<option value={g.id}>{g.name} (anyone can do it)</option>{/each}
      </select>
    </section>
  {/if}

  {#if sharedWith}
    <AssignPicker groupId={sharedWith} bind:assignee bind:rotation turns each="time" />
  {/if}

  {#if store.workflows.size && mode !== 'flexible'}
    <section>
      <h3>Each time</h3>
      <select bind:value={workflowId}>
        <option value="">Just this task</option>
        {#each [...store.workflows.values()] as w (w.id)}<option value={w.id}>Start the multi-step chore “{w.name}”</option>{/each}
      </select>
      {#if workflow?.variants.length}
        <div class="chips loads">
          {#each workflow.variants as v (v.id)}
            <button
              class="chip"
              class:on={variantIds.includes(v.id)}
              aria-pressed={variantIds.includes(v.id)}
              onclick={() => (variantIds = variantIds.includes(v.id) ? variantIds.filter((x) => x !== v.id) : [...variantIds, v.id])}>{v.name}</button>
          {/each}
        </div>
      {/if}
      {#if workflowId}
        <p class="muted help">Each run starts on its day. If the previous run still has open steps, that day is skipped.</p>
      {/if}
    </section>
  {/if}

  {#if store.places.size}
    <section>
      <h3>Place</h3>
      <select bind:value={placeId}>
        <option value="">Anywhere</option>
        {#each store.placeList() as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </section>
  {/if}

  <section>
    <h3>If not done in time</h3>
    <div class="chips">
      {#each types as t (t.id)}
        <button class="chip" class:on={effectiveType === t.id} onclick={() => (typeId = t.id)}>{typeLabel[t.id] ?? t.name}</button>
      {/each}
    </div>
  </section>

  <section class="grid2">
    <div>
      <h3>Estimate</h3>
      <div class="chips">
        {#each [5, 15, 30, 60] as m (m)}
          <button class="chip" class:on={estimate === m} onclick={() => (estimate = estimate === m ? null : m)}>{fmtMinutes(m)}</button>
        {/each}
      </div>
    </div>
    <div>
      <h3>Difficulty</h3>
      <div class="chips">
        {#each ['Easy', 'Medium', 'Hard'] as label, i (label)}
          <button class="chip" class:on={difficulty === i + 1} onclick={() => (difficulty = difficulty === i + 1 ? null : i + 1)}>{label}</button>
        {/each}
      </div>
    </div>
  </section>

  {#if !workflowId}
    <section>
      <h3>Checklist</h3>
      <Checklist items={checklist} onchange={(v) => (checklist = v)} tickable={false} />
      <p class="muted hint">Each occurrence starts with these steps unticked.</p>
    </section>
  {/if}

  <section>
    <h3>Notes</h3>
    <textarea bind:value={notes} rows="3" placeholder="Copied to each occurrence"></textarea>
  </section>

  <footer>
    {#if existing}<button class="btn danger" onclick={end}><Icon name="trash" size={16} /> End routine</button>{:else}<span></span>{/if}
    <button class="btn primary" disabled={!title.trim() || saving} onclick={save}>{existing ? 'Save' : 'Create routine'}</button>
  </footer>
</Sheet>

<style>
  .streak-box {
    padding: 12px 14px;
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .hint {
    font-size: 12px;
    margin: 4px 0 0;
  }
  .title-input {
    font-size: 19px !important;
    font-weight: 600;
  }
  section {
    margin-top: 18px;
  }
  h3 {
    font-size: 12px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    margin-bottom: 8px;
  }
  .modes {
    display: grid;
    gap: 6px;
  }
  .mode {
    display: flex;
    flex-direction: column;
    text-align: left;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
  }
  .mode span {
    font-size: 12px;
    color: var(--muted);
  }
  .mode.on {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 10px;
  }
  .row select,
  .row input[type='date'] {
    width: auto;
  }
  .num {
    width: 72px !important;
  }
  .more {
    margin-top: 10px;
  }
  .more-toggle {
    margin-top: 8px;
    font-size: 13px;
  }
  .loads {
    margin-top: 8px;
  }
  .summary {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--accent);
    font-weight: 600;
    margin: 14px 0 0;
  }
  .grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  label span {
    display: block;
    font-size: 12px;
    color: var(--muted);
    margin-bottom: 4px;
  }
  .help {
    font-size: 12px;
    margin: 6px 0 0;
  }
  code {
    font-size: 12px;
  }
  footer {
    display: flex;
    justify-content: space-between;
    margin-top: 24px;
  }
</style>
