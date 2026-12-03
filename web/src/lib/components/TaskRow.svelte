<script lang="ts">
  import ProjectMark from './ProjectMark.svelte'
  import type { DayEntry } from '../api/types/DayEntry'
  import type { Task } from '../api/types/Task'
  import { fmtMinutes, shortDate } from '../dates'
  import { draggable } from '../dnd.svelte'
  import { hovercard } from '../hovercard.svelte'
  import { isChore, routineStats } from '../routineStats.svelte'
  import { store } from '../store.svelte'
  import { ui } from '../ui.svelte'
  import Check from './Check.svelte'
  import Icon from './Icon.svelte'
  import { checkBackDue, checkBackLabel, isWaiting } from '../waiting'
  import { progress, summary, workedOn } from '../ongoing'

  let {
    task,
    entry = null,
    showProject = false,
    handle = false,
    dragClosed = false,
    planButton = false,
    planDate = null,
    doneDay = null,
  }: {
    task: Task
    entry?: DayEntry | null
    showProject?: boolean
    /** Show a grip: keyboard reorder (arrow keys) and immediate touch drag. */
    handle?: boolean
    /** Allow dragging completed tasks too (the board: Done back to To do). */
    dragClosed?: boolean
    planButton?: boolean
    planDate?: string | null
    /** The day shown: ticked on a past day's page, it was done that day (D-111). */
    doneDay?: string | null
  } = $props()

  const project = $derived(task.project_id ? store.projects.get(task.project_id) : null)
  const type = $derived(store.taskType(task.task_type_id))
  const plannedEntry = $derived(planButton ? store.entryForTask(task.id) : null)
  const target = $derived(planDate ?? store.today)
  const plannedHere = $derived(plannedEntry?.date === target)
  // Ongoing tasks (D-102): the tick says "worked on it" for the day shown, not "done".
  const ongoing = $derived(task.ongoing && task.status === 'open')
  const prog = $derived(ongoing ? progress(task, store.today, store.me?.week_start ?? 1) : null)
  const overdue = $derived(task.status === 'open' && !ongoing && !!task.due_date && task.due_date < store.today)
  const closed = $derived(task.status !== 'open')
  // A routine before its day can't be ticked yet (D-110).
  const early = $derived(store.tooEarly(task))
  const waitingOn = $derived(
    task.blocked ? task.depends_on.map((id) => store.tasks.get(id)).filter((d) => d && d.status === 'open') : [],
  )
  const readyAt = $derived(
    !task.blocked && task.ready_at && task.ready_at > new Date().toISOString()
      ? new Intl.DateTimeFormat('en-GB', { timeZone: store.me?.timezone ?? 'UTC', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(task.ready_at))
      : null,
  )
  const backAt = (iso: string) => checkBackLabel(iso, store.me?.timezone ?? 'UTC', Date.now(), store.me?.locale || undefined)
  // A routine's streak on its occurrences (D-123); chores have none.
  const series = $derived(task.series_id ? store.series.get(task.series_id) : undefined)
  $effect(() => {
    if (task.series_id) routineStats.use()
  })
  const streak = $derived(series && !isChore(series) ? (routineStats.byId[series.id]?.streak ?? 0) : 0)
  const statusLabel: Record<string, string> = { missed: 'Missed', skipped: 'Skipped', wont_do: "Won't do" }
</script>

<div
  class="row"
  class:closed
  class:blocked={task.blocked && task.status === 'open'}
  data-id={entry?.id ?? task.id}
  data-task={task.id}
  use:draggable={{
    disabled: task.status !== 'open' && !(dragClosed && task.status === 'done'),
    item: () => ({
      kind: 'task',
      taskId: task.id,
      entryId: entry?.id,
      durationMin: entry?.duration_min ?? task.estimate_min ?? 30,
    }),
  }}>
  {#if handle}
    <button class="handle" data-handle aria-label="Reorder {task.title} (drag, or use arrow keys)">
      <Icon name="grip" size={16} />
    </button>
  {/if}
  {#if ongoing}
    <span data-nodrag class="check-wrap ongoing" title={workedOn(task, target) ? 'Worked on it' : 'Mark as worked on'}><Check
      done={workedOn(task, target)}
      onclick={() => store.markWorked(task.id, target, !workedOn(task, target))}
      label={workedOn(task, target) ? `Unmark working on ${task.title}` : `Worked on ${task.title}`} /></span>
  {:else if task.status === 'open' || task.status === 'done'}
    <span data-nodrag class="check-wrap" title={early ? store.earlyTitle(task) : undefined}><Check
      done={task.status === 'done'}
      disabled={early}
      title={early ? store.earlyTitle(task) : undefined}
      onclick={() => store.toggleDone(task.id, doneDay ?? undefined)}
      label={task.status === 'done' ? `Mark ${task.title} as not done` : `Complete ${task.title}`} /></span>
  {:else}
    <span class="status-dot" title={statusLabel[task.status]}><Icon name="x" size={12} /></span>
  {/if}
  <button class="main" use:hovercard={task.id} onclick={() => (ui.editing = task.id)}>
    <span class="title">
      {#if entry?.start_time}<span class="time">{entry.start_time}</span>{/if}
      {task.title}
    </span>
    <span class="meta">
      {#if waitingOn.length}
        <span class="tag waiting" title="Can't start until these are done">⏳ Waiting on “{waitingOn[0]!.title}”{waitingOn.length > 1 ? ` +${waitingOn.length - 1}` : ''}</span>
      {/if}
      {#if readyAt}<span class="tag waiting">⏱ Ready at {readyAt}</span>{/if}
      {#if isWaiting(task)}
        <span class="tag waiting" title={task.waiting_note ? `Waiting for ${task.waiting_note}` : 'Waiting for results'}
          ><Icon name="hourglass" size={11} />{task.check_back_at ? `Check back ${backAt(task.check_back_at)}` : 'Waiting'}</span>
      {:else if checkBackDue(task)}
        <span class="tag warn"><Icon name="hourglass" size={11} />Check back now</span>
      {/if}
      {#if task.workflow_steps && task.workflow_step}
        <span class="steps" title="Step {task.workflow_step} of {task.workflow_steps}" aria-label="Step {task.workflow_step} of {task.workflow_steps}">
          {#each Array.from({ length: task.workflow_steps }, (_, i) => i + 1) as i (i)}<i class:done={i < task.workflow_step} class:now={i === task.workflow_step}></i>{/each}
        </span>
      {/if}
      {#if statusLabel[task.status]}<span class="tag danger">{statusLabel[task.status]}</span>{/if}
      {#if showProject && project}
        <span class="project" title={[project.id, ...task.also_project_ids].map((p) => store.projectPath(p)).join('\n')}>
          <ProjectMark {project} size={8} />{project.name}{task.also_project_ids.length ? ` +${task.also_project_ids.length}` : ''}
        </span>
      {/if}
      {#if task.owner_group_id && !task.project_id}
        <span class="groupchip" title="Shared with {store.groupName(task.owner_group_id)}"><Icon name="users" size={12} />{store.groupName(task.owner_group_id)}</span>
      {/if}
      {#if task.status === 'done' && task.owner_group_id && task.completed_by && task.completed_by !== store.me?.id}
        <span class="by">✓ {store.personName(task.completed_by)}</span>
      {:else if task.status === 'open' && task.assignee_user_id}
        <span class="for" class:me={task.assignee_user_id === store.me?.id} title="Assigned to {store.personName(task.assignee_user_id)}"
          >→ {store.personName(task.assignee_user_id)}</span>
      {/if}
      {#if task.place_id && store.places.get(task.place_id)}
        <span class="placechip" class:here={task.place_id === store.currentPlace}><Icon name="pin" size={12} />{store.places.get(task.place_id)?.name}</span>
      {/if}
      {#if task.event_id && store.events.get(task.event_id)}
        <span class="evchip" title="For this calendar event"><Icon name="calendar" size={12} />{store.events.get(task.event_id)?.title}</span>
      {/if}
      {#if prog}
        <span class="tag ongoing-tag" class:warn={prog.over} title="Ongoing: kept at over a period, finished by hand"
          ><Icon name="repeat" size={11} />{prog.over ? 'Period over · finish it?' : `Ongoing · ${summary(prog)}`}</span>
      {/if}
      {#if task.due_date}<span class:overdue><Icon name="calendar" size={12} />{ongoing ? 'until ' : ''}{shortDate(task.due_date, store.today)}</span>{/if}
      {#if task.estimate_min}<span><Icon name="clock" size={12} />{fmtMinutes(task.estimate_min)}</span>{/if}
      {#if task.difficulty}<span class="diff" title="Difficulty">{'●'.repeat(task.difficulty)}{'○'.repeat(3 - task.difficulty)}</span>{/if}
      {#if (task.importance ?? 0) >= 2}<span class="tag accent">Important</span>{/if}
      {#if (task.urgency ?? 0) >= 2}<span class="tag warn">Urgent</span>{/if}
      {#if task.carry_count > 0 && type?.shows_carry_count && task.status === 'open'}<span title="Carried over {task.carry_count} day(s)"><Icon name="repeat" size={12} />{task.carry_count}d</span>{/if}
      {#if type && type.key !== 'carry_on' && !(task.window_end && type.key === 'window')}<span class="tag">{type.name}</span>{/if}
      {#if task.series_id}
        {@const prog = task.window_end ? store.windowProgress(task.series_id, store.today) : null}
        <span title="Routine"><Icon name="repeat" size={12} />{prog && prog.total > 1 ? ` ${prog.done}/${prog.total} this ${store.series.get(task.series_id)?.window ?? 'week'}` : ''}</span>
        {#if streak > 1}<span class="flame" title="{streak} in a row: keep it going">🔥 {streak}</span>{/if}
      {/if}
      {#if task.checklist.length}
        {@const n = task.checklist.filter((i) => i.done).length}
        <span class:all={n === task.checklist.length} title="{n} of {task.checklist.length} steps done"><Icon name="checklist" size={12} />{n}/{task.checklist.length}</span>
      {/if}
      {#if task.notes.trim()}<span title="Has notes">¶</span>{/if}
    </span>
  </button>
  <button data-nodrag class="icon-btn edit" aria-label="Edit {task.title}" title="Edit" onclick={() => (ui.editing = task.id)}>
    <Icon name="edit" size={16} />
  </button>
  {#if planButton && task.status === 'open' && !task.blocked && !store.inIdea(task)}
    <button
      data-nodrag
      class="icon-btn plan"
      class:on={plannedHere}
      aria-label={plannedHere ? `Remove ${task.title} from ${shortDate(target, store.today)}` : `Plan ${task.title} for ${shortDate(target, store.today)}`}
      title={plannedHere ? 'Planned — tap to remove' : plannedEntry ? `Planned for ${shortDate(plannedEntry.date, store.today)}` : 'Plan for today'}
      onclick={() => (plannedHere && plannedEntry ? store.unplan(plannedEntry.id) : store.plan(task.id, target))}>
      <Icon name="sun" />
      {#if plannedEntry && !plannedHere}<span class="badge">{shortDate(plannedEntry.date, store.today).slice(0, 3)}</span>{/if}
    </button>
  {/if}
</div>

<style>
  .flame {
    font-weight: 600;
    color: var(--text);
  }
  .edit {
    flex: none;
    width: 32px;
    height: 32px;
    color: var(--faint);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px 6px 12px;
    min-height: 52px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }
  .check-wrap {
    display: contents;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .handle {
    display: grid;
    place-items: center;
    width: 24px;
    height: 36px;
    margin-left: -6px;
    color: var(--faint);
    cursor: grab;
    touch-action: none;
    border-radius: 6px;
  }
  .handle:active {
    cursor: grabbing;
  }
  .main {
    flex: 1;
    min-width: 0;
    text-align: left;
    padding: 6px 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    overflow-wrap: anywhere;
  }
  .closed .title {
    color: var(--muted);
    text-decoration: line-through;
    text-decoration-color: var(--faint);
  }
  .time {
    font-variant-numeric: tabular-nums;
    font-weight: 650;
    color: var(--accent);
    margin-right: 6px;
  }
  .ongoing :global(.check) {
    border-style: dashed;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 12px;
    color: var(--muted);
  }
  .meta:empty {
    display: none;
  }
  .meta span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .groupchip {
    color: var(--accent);
  }
  .by {
    color: var(--ok);
    font-weight: 600;
  }
  .for.me {
    color: var(--accent);
    font-weight: 600;
  }
  .placechip.here {
    color: var(--accent);
    font-weight: 600;
  }
  .evchip {
    max-width: 14em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .overdue {
    color: var(--danger);
    font-weight: 600;
  }
  .diff {
    letter-spacing: -1px;
    font-size: 9px;
  }
  .tag {
    padding: 0 6px;
    border-radius: 4px;
    background: var(--surface-2);
    font-weight: 600;
    font-size: 11px;
  }
  .tag.accent {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .tag.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .tag.danger {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .row.blocked .main .title {
    color: var(--muted);
  }
  .meta .all {
    color: var(--ok, var(--accent));
  }
  .tag.waiting {
    background: var(--surface-2);
    color: var(--muted);
  }
  .steps {
    gap: 3px !important;
  }
  .steps i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--surface-3);
  }
  .steps i.done {
    background: var(--ok);
  }
  .steps i.now {
    background: var(--accent);
  }
  .status-dot {
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--danger-soft);
    color: var(--danger);
  }
  .plan {
    position: relative;
  }
  .plan.on {
    color: var(--warn);
    background: var(--warn-soft);
  }
  .badge {
    position: absolute;
    bottom: 0;
    right: -2px;
    font-size: 9px;
    font-weight: 700;
    background: var(--surface-3);
    color: var(--muted);
    border-radius: 4px;
    padding: 0 3px;
  }
</style>
