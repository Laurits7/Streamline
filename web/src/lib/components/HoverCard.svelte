<script lang="ts">
  // A task's main facts next to where the mouse rests on it (D-119). Shown by the
  // `hovercard` action; click the task to open its page.
  import { tick } from 'svelte'
  import { placePopover } from '../checklist'
  import { fmtMinutes, shortDate } from '../dates'
  import { hideCard, hover, notesPreview, placeBelow } from '../hovercard.svelte'
  import { router } from '../router.svelte'
  import { store } from '../store.svelte'
  import { isWaiting } from '../waiting'
  import Icon from './Icon.svelte'
  import ProjectMark from './ProjectMark.svelte'

  const task = $derived(hover.taskId ? store.tasks.get(hover.taskId) : undefined)
  const entry = $derived(task ? store.entryForTask(task.id) : undefined)
  const project = $derived(task?.project_id ? store.projects.get(task.project_id) : undefined)
  const steps = $derived(task ? task.checklist.filter((i) => i.done).length : 0)
  const status = $derived(
    !task ? '' : task.status === 'open' ? (isWaiting(task) ? 'Waiting' : task.started_at ? 'In progress' : 'Open') : task.status === 'done' ? 'Done' : task.status === 'wont_do' ? "Won't do" : task.status[0]!.toUpperCase() + task.status.slice(1),
  )

  let el = $state<HTMLDivElement>()
  let pos = $state<{ top: number; left: number } | null>(null)

  $effect(() => {
    const anchor = hover.anchor
    void task
    pos = null
    if (!anchor) return
    tick().then(() => {
      if (!el || !anchor.isConnected) return hideCard()
      const r = anchor.getBoundingClientRect()
      const size = { width: el.offsetWidth, height: el.offsetHeight }
      const view = { width: innerWidth, height: innerHeight }
      // Rows are wide: under them. Small things (timeline items, week cells): beside them.
      pos = r.width > 1.5 * size.width ? placeBelow(r, size, view) : placePopover(r, size, view)
    })
  })

  // Gone when the page changes or scrolls.
  $effect(() => {
    void router.path
    hideCard()
  })
  $effect(() => {
    if (!hover.anchor) return
    addEventListener('scroll', hideCard, { capture: true, passive: true })
    return () => removeEventListener('scroll', hideCard, { capture: true })
  })
</script>

{#if task && hover.anchor}
  <div class="hovercard" role="tooltip" bind:this={el} style:top="{pos?.top ?? 0}px" style:left="{pos?.left ?? 0}px" class:shown={!!pos}>
    <div class="title">{task.title}</div>
    <div class="facts">
      <span class="status" class:done={task.status === 'done'}>{status}</span>
      {#if entry}<span><Icon name="sun" size={12} />{shortDate(entry.date, store.today)}{entry.start_time ? ` ${entry.start_time}` : ''}</span>{/if}
      {#if task.due_date}<span class:overdue={task.status === 'open' && task.due_date < store.today}><Icon name="calendar" size={12} />Due {shortDate(task.due_date, store.today)}</span>{/if}
      {#if task.estimate_min}<span><Icon name="clock" size={12} />{fmtMinutes(task.estimate_min)}</span>{/if}
      {#if task.checklist.length}<span><Icon name="checklist" size={12} />{steps}/{task.checklist.length}</span>{/if}
      {#if task.assignee_user_id}<span>→ {store.personName(task.assignee_user_id)}</span>{/if}
    </div>
    {#if project}<div class="project"><ProjectMark {project} size={8} />{store.projectPath(project.id)}</div>
    {:else if task.owner_group_id}<div class="project"><Icon name="users" size={12} />{store.groupName(task.owner_group_id)}</div>{/if}
    {#if task.notes.trim()}<p class="notes">{notesPreview(task.notes)}</p>{/if}
  </div>
{/if}

<style>
  .hovercard {
    position: fixed;
    z-index: 60;
    width: 300px;
    max-width: calc(100vw - 16px);
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: var(--shadow-lg);
    pointer-events: none;
    font-size: 13px;
    visibility: hidden;
  }
  .hovercard.shown {
    visibility: visible;
    animation: fade 120ms ease-out;
  }
  .title {
    font-weight: 650;
    font-size: 14px;
    margin-bottom: 6px;
    overflow-wrap: anywhere;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    color: var(--muted);
  }
  .facts span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .status {
    font-weight: 600;
  }
  .status.done {
    color: var(--ok, var(--accent));
  }
  .overdue {
    color: var(--danger);
  }
  .project {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    color: var(--muted);
  }
  .notes {
    margin: 8px 0 0;
    color: var(--text);
    line-height: 1.4;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
