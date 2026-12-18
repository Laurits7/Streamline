<script lang="ts">
  // Long-term goals (SPEC §6.10): progress at a glance, milestones and linked work, and
  // the periodic review. Goals form a tree with routines attached and rules under them
  // (D-112).
  import type { Goal } from '../lib/api/types/Goal'
  import type { GoalReview } from '../lib/api/types/GoalReview'
  import { api } from '../lib/api/client'
  import Icon from '../lib/components/Icon.svelte'
  import { longDate, weekOf } from '../lib/dates'
  import { goalTree, parentOptions } from '../lib/goals'
  import { habitChain, habitStreaks, stripSummary, weekStrip } from '../lib/habits'
  import StreakChain from '../lib/components/StreakChain.svelte'
  import { store } from '../lib/store.svelte'
  import { ulid } from '../lib/ulid'

  $effect(() => {
    void store.goals.size
    store.loadGoalProgress()
  })
  const goals = $derived(store.goalList())
  const isOpen = (g: Goal) => g.status === 'active' || g.status === 'paused'
  // The tree of open goals, with the open rules under them (rules without a goal live on
  // the Rules page). A goal under a closed one shows at the top.
  const tree = $derived.by(() => {
    const open = goals.filter((g) => isOpen(g) && g.kind !== 'rule')
    const ids = new Set(open.map((g) => g.id))
    return goalTree([...open, ...goals.filter((g) => g.kind === 'rule' && isOpen(g) && !!g.parent_id && ids.has(g.parent_id))])
  })
  let collapsed = $state<Set<string>>(new Set())
  // Rows whose ancestors are all expanded.
  const rows = $derived.by(() => {
    const out: typeof tree = []
    let hideBelow = Infinity
    for (const row of tree) {
      if (row.depth > hideBelow) continue
      hideBelow = collapsed.has(row.goal.id) ? row.depth : Infinity
      out.push(row)
    }
    return out
  })
  const toggle = (id: string) => {
    const next = new Set(collapsed)
    if (!next.delete(id)) next.add(id)
    collapsed = next
  }
  const closed = $derived(goals.filter((g) => !isOpen(g) && g.kind !== 'rule'))
  let showClosed = $state(false)
  // Sub-goals and rules being added under a goal.
  let subTitle = $state('')
  function addSub(e: Event, parent: Goal, kind: 'outcome' | 'rule') {
    e.preventDefault()
    if (!subTitle.trim()) return
    store.createGoal(subTitle.trim(), null, kind, parent.id)
    subTitle = ''
    collapsed = new Set([...collapsed].filter((x) => x !== parent.id))
  }
  /** Where a goal can move: open outcome goals outside its own subtree, in tree order. */
  const parentChoices = (g: Goal) => goalTree(parentOptions(goals.filter((x) => x.kind === 'outcome' && (isOpen(x) || x.id === g.parent_id)), g.id))
  const seriesTitle = (id: string) => store.series.get(id)?.title ?? 'Routine'
  const ratePart = (r: { done: number; missed: number; rate: number | null }) =>
    r.rate === null ? 'nothing done or missed yet' : `${r.done} of ${r.done + r.missed} done · ${Math.round(r.rate * 100)}%`
  let open = $state<string | null>(null)
  let newTitle = $state('')
  /** A goal is an outcome (reached once) or a habit (kept day by day; D-105). */
  let newKind = $state<'outcome' | 'habit'>('outcome')
  const thisWeek = $derived(weekOf(store.today, store.me?.week_start ?? 1))
  const verdictMark = { yes: '✓', partly: '~', no: '✗' } as const
  let history = $state<GoalReview[]>([])
  $effect(() => {
    const id = open
    history = []
    if (id) api.get<GoalReview[]>(`/goals/${id}/reviews`).then((h) => open === id && (history = h)).catch(() => {})
  })

  const pct = (g: Goal) => {
    const p = store.goalProgress.get(g.id)?.progress
    return p === null || p === undefined ? null : Math.round(p * 100)
  }
  function add(e: Event) {
    e.preventDefault()
    if (!newTitle.trim()) return
    store.createGoal(newTitle.trim(), null, newKind)
    newTitle = ''
  }
  const setMs = (g: Goal, i: number, patch: Partial<Goal['milestones'][number]> | null) =>
    store.updateGoal(g.id, {
      milestones: patch === null ? g.milestones.filter((_, j) => j !== i) : g.milestones.map((m, j) => (j === i ? { ...m, ...patch } : m)),
    })
  let msTitle = $state('')
  function addMilestone(e: Event, g: Goal) {
    e.preventDefault()
    if (!msTitle.trim()) return
    store.updateGoal(g.id, { milestones: [...g.milestones, { id: ulid(), title: msTitle.trim(), due_date: null, done: false }] })
    msTitle = ''
  }
  // Linking tasks: search open tasks by title.
  let taskQ = $state('')
  const taskHits = (g: Goal) =>
    taskQ.trim().length < 2
      ? []
      : [...store.tasks.values()]
          .filter((t) => t.status === 'open' && !g.task_ids.includes(t.id) && t.title.toLowerCase().includes(taskQ.trim().toLowerCase()))
          .slice(0, 8)
  const projectName = (id: string) => store.projects.get(id)?.name ?? 'Project'
  const taskTitle = (id: string) => store.tasks.get(id)?.title ?? 'Task'
</script>

<header class="head">
  <h1>Goals</h1>
  <div class="row">
    {#if store.goalReviewDue()}<a class="btn primary" href="/review"><Icon name="check" size={16} /> Review now</a>{:else}<a class="btn" href="/review">Review</a>{/if}
    <select
      aria-label="How often to review"
      value={store.me?.review_cadence ?? 'weekly'}
      onchange={(e) => store.updateMe({ review_cadence: (e.currentTarget as HTMLSelectElement).value as 'weekly' })}>
      <option value="weekly">Review weekly</option>
      <option value="monthly">Review monthly</option>
      <option value="off">No review reminder</option>
    </select>
  </div>
</header>

{#snippet card(g: Goal, children: number = 0)}
  {@const p = pct(g)}
  {@const prog = store.goalProgress.get(g.id)}
  <article class="card goal" class:open={open === g.id}>
    <button class="summary" onclick={() => (open = open === g.id ? null : g.id)} aria-expanded={open === g.id}>
      <span class="title"
        >{g.title}{#if g.status === 'paused'}<span class="tag">Paused</span>{/if}{#if g.owner_group_id && !g.parent_id}<span class="muted small">
            · {store.groups.get(g.owner_group_id)?.name ?? 'shared'}</span
          >{/if}</span>
      {#if g.kind === 'habit'}
        {@const strip = weekStrip(g, store.habitChecks.values(), thisWeek, store.today)}
        <span class="meta muted small">
          Habit{g.start_date ? ` since ${longDate(g.start_date)}` : ''}{g.target_date ? `, until ${longDate(g.target_date)}` : ''} · this week {stripSummary(strip)}{#if prog?.habit?.streak && prog.habit.streak > 1}{` · ${prog.habit.streak} days in a row`}{/if}
        </span>
        <span class="strip" aria-hidden="true">
          {#each strip as d (d.date)}<i class={d.answer ?? ''} class:off={!d.inPeriod || d.future}></i>{/each}
        </span>
      {:else}
        <span class="meta muted small">
          {#if g.target_date}by {longDate(g.target_date)} · {/if}{g.milestones.filter((m) => m.done).length}/{g.milestones.length} milestones{#if prog && prog.tasks}{` · ${prog.tasks_done}/${prog.tasks} tasks`}{/if}{#if g.series_ids.length}{` · ${g.series_ids.length} routine${g.series_ids.length === 1 ? '' : 's'}`}{/if}{#if children}{` · ${children} part${children === 1 ? '' : 's'} below`}{/if}{#if g.progress_override !== null}{' · set by hand'}{/if}
        </span>
      {/if}
      <span class="progress" aria-label={g.kind === 'habit' ? `${p ?? 0}% good days in the last four weeks` : `${p ?? 0}% done`}><span style:width="{p ?? 0}%"></span></span>
      <span class="pct">{p === null ? '–' : `${p}%`}</span>
    </button>
    {#if open === g.id}
      <div class="detail">
        <label><span>Title</span><input type="text" value={g.title} onchange={(e) => store.updateGoal(g.id, { title: (e.currentTarget as HTMLInputElement).value })} /></label>
        <label><span>{g.kind === 'habit' ? 'Why, and what counts as a good day' : 'Why it matters / what done looks like'}</span><textarea rows="3" value={g.description} onchange={(e) => store.updateGoal(g.id, { description: (e.currentTarget as HTMLTextAreaElement).value })}></textarea></label>
        <div class="grid3">
          {#if g.kind === 'habit'}
            <label><span>From</span><input type="date" value={g.start_date ?? ''} onchange={(e) => store.updateGoal(g.id, { start_date: (e.currentTarget as HTMLInputElement).value || null })} /></label>
            <label><span>Until (empty: for good)</span><input type="date" value={g.target_date ?? ''} onchange={(e) => store.updateGoal(g.id, { target_date: (e.currentTarget as HTMLInputElement).value || null })} /></label>
          {:else}
            <label><span>Target date</span><input type="date" value={g.target_date ?? ''} onchange={(e) => store.updateGoal(g.id, { target_date: (e.currentTarget as HTMLInputElement).value || null })} /></label>
          {/if}
          <label>
            <span>Status</span>
            <select value={g.status} onchange={(e) => store.updateGoal(g.id, { status: (e.currentTarget as HTMLSelectElement).value as 'active' })}>
              <option value="active">Active</option>
              <option value="paused">Paused</option>
              <option value="achieved">Achieved 🎉</option>
              <option value="dropped">Dropped</option>
            </select>
          </label>
          <label>
            <span>Under</span>
            <select value={g.parent_id ?? ''} onchange={(e) => store.updateGoal(g.id, { parent_id: (e.currentTarget as HTMLSelectElement).value || null })}>
              <option value="">— Top level —</option>
              {#each parentChoices(g) as { goal: x, depth } (x.id)}<option value={x.id}>{'   '.repeat(depth)}{x.title}</option>{/each}
            </select>
          </label>
          {#if !g.parent_id}
            <label>
              <span>Shared with</span>
              <select value={g.owner_group_id ?? ''} onchange={(e) => store.updateGoal(g.id, { owner_group_id: (e.currentTarget as HTMLSelectElement).value || null })}>
                <option value="">Only me</option>
                {#each store.myGroups() as gr (gr.id)}<option value={gr.id}>{gr.name}</option>{/each}
              </select>
            </label>
          {/if}
        </div>
        {#if g.parent_id && g.owner_group_id}<p class="muted small"><Icon name="users" size={12} /> Shared with {store.groups.get(g.owner_group_id)?.name ?? 'a group'} together with its top-level goal.</p>{/if}

        {#if g.kind === 'habit'}
          {@const h = prog?.habit}
          {@const hs = habitStreaks(g.id, store.habitChecks.values(), store.today)}
          <h3>How it's going</h3>
          <StreakChain cells={habitChain(g, store.habitChecks.values(), store.today)} current={hs.current} best={hs.best} />
          <p class="muted small">
            Answer it each day in the reflection (Today's Track card, Summary &amp; journal, or the evening planning): yes, partly or no.
            {#if h}Last four weeks: {h.yes} good, {h.partly} partly, {h.no} not, {h.unanswered} not answered{p !== null ? ` (${p}% good days, partly counts half)` : ''}.{/if}
          </p>
        {:else}
        <h3>Milestones</h3>
        {#each g.milestones as m, i (m.id)}
          <div class="ms">
            <input type="checkbox" checked={m.done} aria-label="Done: {m.title}" onchange={(e) => setMs(g, i, { done: (e.currentTarget as HTMLInputElement).checked })} />
            <input class="mtitle" class:done={m.done} type="text" value={m.title} aria-label="Milestone" onchange={(e) => setMs(g, i, { title: (e.currentTarget as HTMLInputElement).value })} />
            <input class="mdate" type="date" value={m.due_date ?? ''} aria-label="Due" onchange={(e) => setMs(g, i, { due_date: (e.currentTarget as HTMLInputElement).value || null })} />
            <button class="icon-btn" aria-label="Remove milestone" onclick={() => setMs(g, i, null)}><Icon name="x" size={14} /></button>
          </div>
        {/each}
        <form class="row" onsubmit={(e) => addMilestone(e, g)}>
          <input type="text" bind:value={msTitle} placeholder="Add a milestone" />
          <button class="btn small" type="submit">Add</button>
        </form>

        <h3>Linked work</h3>
        <p class="muted small">
          Progress is the average of its parts: its milestones and linked work together (done tasks in linked projects, with their subprojects, and
          linked tasks), each routine, and each goal below it (achieved ones count fully; dropped ones and rules don't count).
        </p>
        <div class="chips">
          {#each g.project_ids as pid (pid)}
            <span class="chip"><Icon name="folder" size={12} /> {projectName(pid)}<button aria-label="Unlink" onclick={() => store.updateGoal(g.id, { project_ids: g.project_ids.filter((x) => x !== pid) })}>×</button></span>
          {/each}
          {#each g.task_ids as tid (tid)}
            <span class="chip">{taskTitle(tid)}<button aria-label="Unlink" onclick={() => store.updateGoal(g.id, { task_ids: g.task_ids.filter((x) => x !== tid) })}>×</button></span>
          {/each}
        </div>
        <div class="row">
          <select
            value=""
            aria-label="Link a project"
            onchange={(e) => {
              const v = (e.currentTarget as HTMLSelectElement).value
              if (v) store.updateGoal(g.id, { project_ids: [...g.project_ids, v] })
              ;(e.currentTarget as HTMLSelectElement).value = ''
            }}>
            <option value="">+ Link a project…</option>
            {#each [...store.projects.values()].filter((p) => !p.archived_at && !g.project_ids.includes(p.id)) as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
          </select>
          <input type="search" bind:value={taskQ} placeholder="+ Link a task (search)" aria-label="Find a task to link" />
        </div>
        {#if taskHits(g).length}
          <ul class="hits">
            {#each taskHits(g) as t (t.id)}
              <li><button onclick={() => { store.updateGoal(g.id, { task_ids: [...g.task_ids, t.id] }); taskQ = '' }}>{t.title}</button></li>
            {/each}
          </ul>
        {/if}

        <h3>Routines</h3>
        <p class="muted small">Each counts with its share of done runs over the last four weeks (skipped ones don't count).</p>
        {#if g.series_ids.length}
          <ul class="routines">
            {#each g.series_ids as sid (sid)}
              {@const r = prog?.routines.find((x) => x.series_id === sid)}
              <li>
                <Icon name="repeat" size={13} /> {seriesTitle(sid)}
                <span class="muted small">{r ? ratePart(r) : store.series.has(sid) ? '' : 'ended or not visible to you'}</span>
                <button class="icon-btn" aria-label="Detach {seriesTitle(sid)}" onclick={() => store.updateGoal(g.id, { series_ids: g.series_ids.filter((x) => x !== sid) })}><Icon name="x" size={14} /></button>
              </li>
            {/each}
          </ul>
        {/if}
        <select
          value=""
          aria-label="Attach a routine"
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value
            if (v) store.updateGoal(g.id, { series_ids: [...g.series_ids, v] })
            ;(e.currentTarget as HTMLSelectElement).value = ''
          }}>
          <option value="">+ Attach a routine…</option>
          {#each store.activeSeries().filter((s) => !g.series_ids.includes(s.id)) as s (s.id)}<option value={s.id}>{s.title}</option>{/each}
        </select>

        <h3>Parts below it</h3>
        <form class="row" onsubmit={(e) => addSub(e, g, 'outcome')}>
          <input type="text" bind:value={subTitle} placeholder="e.g. Have good health" aria-label="New sub-goal or rule" />
          <button class="btn small" type="submit">Add sub-goal</button>
          <button class="btn small" type="button" onclick={(e) => addSub(e, g, 'rule')} title="A rule for yourself, like “Eat less junk”">Add rule</button>
        </form>
        {/if}

        {#if g.kind !== 'habit'}
        <h3>Progress</h3>
        <label class="check">
          <input type="checkbox" checked={g.progress_override !== null} onchange={(e) => store.updateGoal(g.id, { progress_override: (e.currentTarget as HTMLInputElement).checked ? (prog?.derived ?? 0) : null })} />
          Set progress by hand{#if prog?.derived !== null && prog?.derived !== undefined}{` (derived: ${Math.round(prog.derived * 100)}%)`}{/if}
        </label>
        {#if g.progress_override !== null}
          <input type="range" min="0" max="100" step="5" value={Math.round(g.progress_override * 100)} aria-label="Progress" onchange={(e) => store.updateGoal(g.id, { progress_override: Number((e.currentTarget as HTMLInputElement).value) / 100 })} />
        {/if}
        {/if}

        {#if history.length}
          <h3>Review notes</h3>
          <ul class="history">
            {#each history as h (h.id)}
              <li><span class="muted small">{longDate(h.date)}{h.progress !== null ? ` · ${Math.round(h.progress * 100)}%` : ''}</span>{#if h.verdict}<span class="verdict {h.verdict}" title="The week: {h.verdict}">{verdictMark[h.verdict as 'yes']}</span>{/if} {h.note || '—'}</li>
            {/each}
          </ul>
        {/if}
        <button
          class="btn small danger"
          onclick={() => confirm(`Delete “${g.title}”? Linked work stays${children ? ', and what’s below it moves up a level' : ''}.`) && store.deleteGoal(g.id)}
          >Delete goal</button>
      </div>
    {/if}
  </article>
{/snippet}

<form class="row new" onsubmit={add}>
  <div class="kinds" role="radiogroup" aria-label="Kind of goal">
    <button type="button" class="chip" class:on={newKind === 'outcome'} role="radio" aria-checked={newKind === 'outcome'} onclick={() => (newKind = 'outcome')} title="Something to reach once, with milestones and linked work">Goal</button>
    <button type="button" class="chip" class:on={newKind === 'habit'} role="radio" aria-checked={newKind === 'habit'} onclick={() => (newKind = 'habit')} title="Something to keep doing (or not doing), answered day by day">Habit</button>
  </div>
  <input type="text" bind:value={newTitle} placeholder={newKind === 'habit' ? 'A habit, e.g. No sweets today' : 'A new goal, e.g. Run a half marathon'} aria-label={newKind === 'habit' ? 'New habit' : 'New goal'} />
  <button class="btn primary" type="submit">{newKind === 'habit' ? 'Add habit' : 'Add goal'}</button>
</form>

<div class="tree">
  {#each rows as { goal: g, depth, children } (g.id)}
    <div class="node" style:--depth={depth}>
      {#if children}
        <button class="icon-btn fold" onclick={() => toggle(g.id)} aria-expanded={!collapsed.has(g.id)} aria-label="{collapsed.has(g.id) ? 'Show' : 'Hide'} what's below {g.title}">
          <Icon name={collapsed.has(g.id) ? 'right' : 'left'} size={14} />
        </button>
      {:else}<span class="fold" aria-hidden="true"></span>{/if}
      {#if g.kind === 'rule'}
        <a class="card rule-row" href="/rules">
          <span class="rule-mark">Rule</span>
          <span>{g.title}</span>
          <span class="muted small">{g.start_date ? `since ${longDate(g.start_date)}` : ''}{g.target_date ? ` · until ${longDate(g.target_date)}` : ''}{g.status === 'paused' ? ' · paused' : ''}</span>
        </a>
      {:else}
        {@render card(g, children)}
      {/if}
    </div>
  {:else}
    <p class="muted">No active goals yet. Add one above, then link projects, tasks and routines so everyday work counts towards it. Big goals can have goals below them: “Have a good life” → “Have good health” → a running routine.</p>
  {/each}
</div>
{#if closed.length}
  <button class="section-title toggle" onclick={() => (showClosed = !showClosed)} aria-expanded={showClosed}>
    <Icon name={showClosed ? 'left' : 'right'} size={14} /> Achieved & dropped ({closed.length})
  </button>
  {#if showClosed}<div class="cards">{#each closed as g (g.id)}{@render card(g)}{/each}</div>{/if}
{/if}

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
  }
  h1 {
    font-size: 28px;
    font-weight: 750;
    letter-spacing: -0.02em;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .row select {
    width: auto;
  }
  .new {
    margin-bottom: 14px;
  }
  .new input {
    flex: 1 1 200px;
  }
  .kinds {
    display: flex;
    gap: 6px;
  }
  .strip {
    grid-column: 1 / 2;
    display: flex;
    gap: 3px;
  }
  .strip i {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .strip i.yes {
    background: var(--success, #16a34a);
    border-color: transparent;
  }
  .strip i.partly {
    background: var(--warn, #d97706);
    border-color: transparent;
  }
  .strip i.no {
    background: var(--danger);
    border-color: transparent;
  }
  .strip i.off {
    opacity: 0.35;
  }
  .verdict {
    margin-left: 6px;
    font-weight: 700;
  }
  .verdict.yes {
    color: var(--success, #16a34a);
  }
  .verdict.no {
    color: var(--danger);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(420px, 1fr));
    gap: 12px;
    align-items: start;
    margin-bottom: 12px;
  }
  @media (max-width: 560px) {
    .cards {
      grid-template-columns: 1fr;
    }
  }
  .goal.open {
    grid-column: 1 / -1;
  }
  .tree {
    display: grid;
    gap: 8px;
    margin-bottom: 12px;
  }
  .node {
    display: flex;
    gap: 4px;
    align-items: flex-start;
    padding-left: calc(var(--depth) * 22px);
  }
  .node > :global(.card) {
    flex: 1;
    min-width: 0;
  }
  @media (max-width: 560px) {
    .node {
      padding-left: calc(var(--depth) * 12px);
    }
  }
  .fold {
    flex: 0 0 28px;
    margin-top: 10px;
  }
  .rule-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    padding: 10px 16px;
    color: inherit;
    text-decoration: none;
  }
  .rule-mark,
  .tag {
    font-size: 11px;
    font-weight: 650;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .tag {
    margin-left: 8px;
  }
  .rule-mark {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .routines {
    list-style: none;
    padding: 0;
    margin: 0 0 8px;
  }
  .routines li {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 14px;
  }
  .goal {
    overflow: hidden;
  }
  .summary {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 12px;
    width: 100%;
    text-align: left;
    padding: 12px 16px;
  }
  .title {
    font-weight: 650;
    font-size: 16px;
  }
  .meta {
    grid-column: 1 / 2;
  }
  .progress {
    grid-column: 1 / 2;
    height: 8px;
    border-radius: 4px;
    background: var(--border);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--ok);
    transition: width 200ms;
  }
  .pct {
    grid-column: 2;
    grid-row: 1 / 4;
    align-self: center;
    font-size: 20px;
    font-weight: 700;
  }
  .detail {
    padding: 0 16px 16px;
    border-top: 1px solid var(--border);
  }
  label {
    display: block;
    margin: 10px 0 0;
  }
  label span {
    display: block;
    font-size: 12px;
    color: var(--muted);
    margin-bottom: 3px;
  }
  .grid3 {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 0 12px;
  }
  h3 {
    font-size: 14px;
    margin: 16px 0 6px;
  }
  .ms {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-bottom: 4px;
  }
  .mtitle {
    flex: 1;
  }
  .mtitle.done {
    text-decoration: line-through;
    color: var(--muted);
  }
  .mdate {
    width: auto;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 8px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    padding: 2px 4px 2px 10px;
    border-radius: 999px;
    background: var(--accent-soft);
  }
  .chip button {
    padding: 0 6px;
    color: var(--muted);
  }
  .hits {
    list-style: none;
    padding: 0;
    margin: 4px 0 0;
  }
  .hits button {
    padding: 4px 6px;
    color: var(--accent);
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  input[type='range'] {
    width: 100%;
  }
  .history {
    list-style: none;
    padding: 0;
    margin: 0 0 12px;
    font-size: 14px;
  }
  .history li {
    padding: 4px 0;
    border-bottom: 1px solid var(--border);
  }
  .small {
    font-size: 12px;
  }
  .toggle {
    width: 100%;
  }
</style>
