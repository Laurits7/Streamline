<script lang="ts">
  // Day timeline: drop tasks on it to give them a time, drag blocks to move them, drag a
  // block's top or bottom edge to change its times (15-minute steps), and draw on empty
  // time to add a task or a time block there (touch: hold first, D-118). Calendar events
  // are shown alongside, read-only. Items with a checklist open it in a popover on hover,
  // long-press (touch) or their "2/4" chip (D-81).
  import { tick, untrack } from 'svelte'
  import type { DayEntry } from '../api/types/DayEntry'
  import type { Task } from '../api/types/Task'
  import { fmtMinutes } from '../dates'
  import { announce } from '../announce.svelte'
  import { timeRange, type DayEvent } from '../calendar'
  import { layoutLanes, type Slot } from '../lanes'
  import { dnd, draggable, droppable, type DragItem } from '../dnd.svelte'
  import { store } from '../store.svelte'
  import { ui } from '../ui.svelte'
  import { hovercard } from '../hovercard.svelte'
  import { DAY, SNAP, drawRange, endTime, hhmm, moveRange, resizeEnd, resizeStart, toMin, type Range } from '../timegrid'
  import BlockSheet from './BlockSheet.svelte'
  import Check from './Check.svelte'
  import ChecklistPopover from './ChecklistPopover.svelte'
  import Icon from './Icon.svelte'

  type Item = { entry: DayEntry; task: Task }
  let {
    date,
    items,
    now = null,
    markers = [],
  }: {
    date: string
    items: Item[]
    now?: string | null
    /** Check-back times of tasks waiting for results (D-70). */
    markers?: { id: string; title: string; time: string }[]
  } = $props()
  const events = $derived(store.dayEvents(date).timed)
  const timeBlocks = $derived(store.blocksOn(date))
  // Tasks and events are marked only for clashes involving a task; blocks for any (D-58).
  const dayConflicts = $derived(store.dayConflicts(date))
  const clashes = $derived(
    new Set(dayConflicts.filter((c) => c.aKind === 'task' || c.bKind === 'task').flatMap((c) => [c.a, c.b])),
  )
  const blockClashes = $derived(new Set(dayConflicts.flatMap((c) => [c.a, c.b])))
  let editingBlock = $state<string | null>(null)
  let moving = $state<{ id: string; start: number; end: number } | null>(null)

  // Checklist popover (D-81). Hover opens it after a short pause and it stays while the
  // pointer moves between the item and the popover.
  let pop = $state<{ taskId: string; anchor: HTMLElement; focus: boolean } | null>(null)
  let hoverTimer: ReturnType<typeof setTimeout> | undefined
  let heldAt = 0 // a long-press opened the popover: swallow the tap that ends it
  const openPop = (taskId: string, anchor: HTMLElement, focus = false) => {
    clearTimeout(hoverTimer)
    pop = { taskId, anchor, focus }
  }
  const closePop = () => {
    clearTimeout(hoverTimer)
    pop = null
  }
  const hoverIn = (e: PointerEvent, taskId: string) => {
    if (e.pointerType !== 'mouse' || dnd.item) return
    const anchor = e.currentTarget as HTMLElement
    clearTimeout(hoverTimer)
    if (pop?.taskId !== taskId) hoverTimer = setTimeout(() => openPop(taskId, anchor), 300)
  }
  const hoverOut = (e: PointerEvent) => {
    if (e.pointerType !== 'mouse') return
    clearTimeout(hoverTimer)
    if (pop && !pop.focus) hoverTimer = setTimeout(closePop, 250)
  }
  $effect(() => {
    if (dnd.item) untrack(closePop)
  })

  const PX = 0.9 // pixels per minute (54 px per hour)
  const MIN_H = 26 // shortest an item is drawn (minutes): one line of text
  const durOf = (i: Item) => i.entry.duration_min ?? i.task.estimate_min ?? 30

  let scroller: HTMLDivElement
  let grid: HTMLDivElement
  let preview = $state<{ start: number; dur: number } | null>(null)
  let resizing = $state<{ id: string; start: number; dur: number } | null>(null)

  type Block = Item & Slot
  type EventBlock = DayEvent & Slot
  const layout = $derived.by(() => {
    const tasks: Block[] = items.map((i) => ({
      ...i,
      start: resizing?.id === i.entry.id ? resizing.start : toMin(i.entry.start_time!),
      dur: resizing?.id === i.entry.id ? resizing.dur : durOf(i),
      lane: 0,
      lanes: 1,
    }))
    const evs: EventBlock[] = events.map((d) => ({ ...d, lane: 0, lanes: 1 }))
    layoutLanes<Slot>([...evs, ...tasks], MIN_H)
    return { tasks, evs }
  })
  const blocks = $derived(layout.tasks)
  const eventBlocks = $derived(layout.evs)

  const nowMin = $derived(now ? toMin(now) : null)

  // Scroll to "now" (today) or the first scheduled item when the day changes.
  $effect(() => {
    date
    untrack(() => {
      const first = Math.min(blocks[0]?.start ?? 1440, eventBlocks[0]?.start ?? 1440)
      const target = nowMin !== null ? nowMin - 60 : (first < 1440 ? first : 8 * 60) - 30
      tick().then(() => scroller && (scroller.scrollTop = Math.max(0, target * PX)))
    })
  })

  function minutesAt(y: number, item: DragItem) {
    const r = grid.getBoundingClientRect()
    const offset = item.kind === 'task' ? (item.grabOffsetMin ?? 0) : 0
    const m = Math.round(((y - r.top) / PX - offset) / SNAP) * SNAP
    return Math.max(0, Math.min(24 * 60 - SNAP, m))
  }

  function schedule(item: DragItem, start: number) {
    if (item.kind !== 'task') return
    const time = hhmm(start)
    announce(`Scheduled “${store.tasks.get(item.taskId)?.title}” at ${time}`)
    if (item.entryId && store.entries.get(item.entryId)?.date === date) store.updateEntry(item.entryId, { start_time: time })
    else store.plan(item.taskId, date, { startTime: time })
  }

  // Time blocks: drag the label to move (a click opens the editor), drag an edge to resize.
  function blockDrag(e: PointerEvent, id: string, start: number, end: number, mode: 'move' | 'end' | 'start') {
    e.preventDefault()
    e.stopPropagation()
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const y0 = e.clientY
    let moved = false
    const move = (ev: PointerEvent) => {
      const delta = (ev.clientY - y0) / PX
      if (Math.abs(ev.clientY - y0) > 4) moved = true
      const r = { start, end }
      moving = { id, ...(mode === 'move' ? moveRange(r, delta) : mode === 'end' ? resizeEnd(r, delta) : resizeStart(r, delta)) }
    }
    const up = () => {
      el.removeEventListener('pointermove', move)
      el.removeEventListener('pointerup', up)
      el.removeEventListener('pointercancel', up)
      if (!moved && mode === 'move') editingBlock = id
      else if (moving && (moving.start !== start || moving.end !== end)) {
        store.updateBlock(id, { start_time: hhmm(moving.start), end_time: endTime(moving.end) })
        announce(`Block moved to ${hhmm(moving.start)}–${hhmm(moving.end)}`)
      }
      moving = null
    }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', up)
    el.addEventListener('pointercancel', up)
  }

  /** Drag a task's bottom edge (its length) or top edge (its start; the end stays). */
  function startResize(e: PointerEvent, b: Block, edge: 'end' | 'start' = 'end') {
    e.preventDefault()
    e.stopPropagation()
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const y0 = e.clientY
    const r0 = { start: b.start, end: b.start + b.dur }
    resizing = { id: b.entry.id, start: b.start, dur: b.dur }
    const move = (ev: PointerEvent) => {
      const delta = (ev.clientY - y0) / PX
      const r = edge === 'end' ? resizeEnd(r0, delta) : resizeStart(r0, delta)
      resizing = { id: b.entry.id, start: r.start, dur: r.end - r.start }
    }
    const up = () => {
      el.removeEventListener('pointermove', move)
      el.removeEventListener('pointerup', up)
      el.removeEventListener('pointercancel', up)
      const r = resizing
      resizing = null
      if (!r || (r.start === r0.start && r.dur === b.dur)) return
      if (edge === 'end') store.updateEntry(b.entry.id, { duration_min: r.dur })
      else store.updateEntry(b.entry.id, { start_time: hhmm(r.start), duration_min: r.dur })
      announce(`${b.task.title}: ${hhmm(r.start)}–${hhmm(r.start + r.dur)}`)
    }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', up)
    el.addEventListener('pointercancel', up)
  }

  // Drawing on empty time (D-118): press and drag (mouse), or hold and drag (touch, so
  // scrolling still works), then name it: a task or a time block for that range.
  let drawing = $state<Range | null>(null)
  let draft = $state<Range | null>(null)
  let draftTitle = $state('')
  let drawTouch = false
  const minuteAtY = (y: number) => (y - grid.getBoundingClientRect().top) / PX
  function drawDown(e: PointerEvent) {
    if (e.button !== 0 || !e.isPrimary || dnd.item || resizing || moving) return
    if ((e.target as HTMLElement).closest('.block, .event, .band-label, .band-resize, .checkback, .draft, button, input, a')) return
    const a = minuteAtY(e.clientY)
    const sx = e.clientX
    const sy = e.clientY
    const touch = e.pointerType !== 'mouse'
    let started = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const begin = () => {
      started = true
      drawTouch = touch
      draft = null
      drawing = drawRange(a, a)
      if (touch) navigator.vibrate?.(12)
    }
    const move = (ev: PointerEvent) => {
      if (!started) {
        const dist = Math.hypot(ev.clientX - sx, ev.clientY - sy)
        if (touch) {
          if (dist > 8) cleanup() // the finger moved first: it's a scroll
          return
        }
        if (dist < 6) return
        begin()
      }
      drawing = drawRange(a, minuteAtY(ev.clientY))
    }
    const cleanup = () => {
      clearTimeout(timer)
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', cleanup)
      drawing = null
      drawTouch = false
    }
    const up = () => {
      const r = drawing
      cleanup()
      if (started && r) {
        draft = r
        draftTitle = ''
      }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', cleanup)
    if (touch) timer = setTimeout(begin, 400)
  }
  // Once a touch draw has begun, the finger draws instead of scrolling.
  $effect(() => {
    const stop = (e: Event) => drawTouch && e.preventDefault()
    grid.addEventListener('touchmove', stop, { passive: false })
    grid.addEventListener('contextmenu', stop)
    return () => {
      grid.removeEventListener('touchmove', stop)
      grid.removeEventListener('contextmenu', stop)
    }
  })
  function addDraftTask(e: Event) {
    e.preventDefault()
    const title = draftTitle.trim()
    if (!draft || !title) return
    store.createTask({ title, day: date, startTime: hhmm(draft.start), durationMin: draft.end - draft.start })
    announce(`Added “${title}” at ${hhmm(draft.start)}`)
    draft = null
  }
  function addDraftBlock() {
    if (!draft) return
    store.createBlock(date, { title: draftTitle.trim() || 'Block', start_time: hhmm(draft.start), end_time: endTime(draft.end), energy: null })
    draft = null
  }
  const focusNow = (node: HTMLElement) => {
    node.focus()
  }

  function resizeKey(e: KeyboardEvent, b: Block) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
    e.preventDefault()
    const dur = Math.max(SNAP, b.dur + (e.key === 'ArrowDown' ? SNAP : -SNAP))
    store.updateEntry(b.entry.id, { duration_min: dur })
  }
</script>

<div class="timeline card" data-tour="timeline">
  <div class="scroller" bind:this={scroller} data-autoscroll>
    <div
      class="grid"
      bind:this={grid}
      style:height="{24 * 60 * PX}px"
      role="presentation"
      onpointerdown={drawDown}
      use:droppable={{
        accepts: (it) => it.kind === 'task',
        over: (it, at) => (preview = { start: minutesAt(at.y, it), dur: it.kind === 'task' ? it.durationMin : 30 }),
        leave: () => (preview = null),
        drop: (it, at) => {
          preview = null
          schedule(it, minutesAt(at.y, it))
        },
      }}>
      {#each Array.from({ length: 24 }, (_, h) => h) as h (h)}
        <div class="hour" style:top="{h * 60 * PX}px"><span>{String(h).padStart(2, '0')}:00</span></div>
      {/each}
      <div class="bands">
        {#each timeBlocks as tb (tb.id)}
          {@const s = moving?.id === tb.id ? moving.start : toMin(tb.start_time)}
          {@const en = moving?.id === tb.id ? moving.end : toMin(tb.end_time)}
          <div class="band" class:clash={blockClashes.has(tb.id)} style:top="{s * PX}px" style:height="{(en - s) * PX}px">
            <button
              class="band-label"
              data-nodrag
              title="{tb.title} · {hhmm(s)}–{hhmm(en)}. Drag to move, click to edit."
              onpointerdown={(e) => blockDrag(e, tb.id, toMin(tb.start_time), toMin(tb.end_time), 'move')}
              onkeydown={(e) => e.key === 'Enter' && (editingBlock = tb.id)}>
              {tb.title}{tb.energy ? ` · ${tb.energy}` : ''}
            </button>
            {#if en - s >= 45}
              <div
                class="band-resize top"
                data-nodrag
                role="slider"
                tabindex="0"
                aria-label="Start of {tb.title}"
                aria-valuenow={s}
                aria-valuetext={hhmm(s)}
                onpointerdown={(e) => blockDrag(e, tb.id, toMin(tb.start_time), toMin(tb.end_time), 'start')}
                onkeydown={(e) => {
                  if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
                  e.preventDefault()
                  const start = Math.max(0, Math.min(en - SNAP, s + (e.key === 'ArrowDown' ? SNAP : -SNAP)))
                  store.updateBlock(tb.id, { start_time: hhmm(start) })
                }}>
              </div>
            {/if}
            <div
              class="band-resize"
              data-nodrag
              role="slider"
              tabindex="0"
              aria-label="End of {tb.title}"
              aria-valuenow={en}
              aria-valuetext={hhmm(en)}
              onpointerdown={(e) => blockDrag(e, tb.id, toMin(tb.start_time), toMin(tb.end_time), 'end')}
              onkeydown={(e) => {
                if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
                e.preventDefault()
                const end = Math.max(s + SNAP, Math.min(DAY - 1, en + (e.key === 'ArrowDown' ? SNAP : -SNAP)))
                store.updateBlock(tb.id, { end_time: hhmm(end) })
              }}>
            </div>
          </div>
        {/each}
      </div>
      <div class="lanes">
        {#if preview}
          <div class="preview" style:top="{preview.start * PX}px" style:height="{Math.max(preview.dur, SNAP) * PX}px">
            {hhmm(preview.start)}–{hhmm(Math.min(preview.start + preview.dur, 1440))}
          </div>
        {/if}
        {#if drawing ?? draft}
          {@const r = (drawing ?? draft)!}
          <div class="preview drawn" style:top="{r.start * PX}px" style:height="{(r.end - r.start) * PX}px">
            {hhmm(r.start)}–{hhmm(r.end)} · {fmtMinutes(r.end - r.start)}
          </div>
        {/if}
        {#each eventBlocks as ev (ev.event.id)}
          {@const project = store.eventProject(ev.event)}
          {@const todos = store.eventTasks(ev.event.id)}
          {@const openTodos = todos.filter((t) => t.status === 'open').length}
          <button
            type="button"
            class="event"
            class:short={ev.dur < 40}
            class:free={!ev.event.busy}
            class:clash={clashes.has(ev.event.id)}
            style:--cal={ev.color}
            style:top="{ev.start * PX}px"
            style:height="{Math.max(ev.dur, MIN_H) * PX - 2}px"
            style:left="{(ev.lane / ev.lanes) * 100}%"
            style:width="calc({100 / ev.lanes}% - 3px)"
            title="{ev.event.title} · {timeRange(ev)}{ev.event.location ? ` · ${ev.event.location}` : ''}{project ? ` · ${project.name}` : ''}"
            onclick={() => (ui.event = ev.event.id)}>
            <span class="title">
              {ev.event.title}
              {#if todos.length}<span class="todos" class:all={!openTodos} aria-label="{openTodos} of {todos.length} todos open"><Icon name="check" size={11} />{todos.length - openTodos}/{todos.length}</span>{/if}
            </span>
            <span class="time">{timeRange(ev)}{ev.event.location ? ` · ${ev.event.location}` : ''}{#if project}<span class="proj">{' · '}<i style:background={project.color ?? 'var(--faint)'}></i>{project.name}</span>{/if}</span>
          </button>
        {/each}
        {#each blocks as b (b.entry.id)}
          <div
            class="block"
            class:done={b.task.status !== 'open'}
            class:clash={clashes.has(b.entry.id)}
            class:short={b.dur < 40}
            class:has-steps={b.task.checklist.length > 0}
            style:top="{b.start * PX}px"
            style:height="{Math.max(b.dur, MIN_H) * PX - 2}px"
            style:left="{(b.lane / b.lanes) * 100}%"
            style:width="calc({100 / b.lanes}% - 3px)"
            data-id={b.entry.id}
            role="group"
            aria-label={b.task.title}
            onpointerenter={(e) => b.task.checklist.length && hoverIn(e, b.task.id)}
            onpointerleave={hoverOut}
            use:draggable={{
              disabled: b.task.status !== 'open',
              hold: () => {
                const anchor = grid.querySelector<HTMLElement>(`.block[data-id="${b.entry.id}"]`)
                if (!b.task.checklist.length || !anchor) return false
                heldAt = Date.now()
                openPop(b.task.id, anchor)
                return true
              },
              item: (down, node) => ({
                kind: 'task',
                taskId: b.task.id,
                entryId: b.entry.id,
                durationMin: b.dur,
                grabOffsetMin: (down.clientY - node.getBoundingClientRect().top) / PX,
              }),
            }}>
            <span data-nodrag class="chk">
              <Check
                done={b.task.status === 'done'}
                disabled={store.tooEarly(b.task)}
                title={store.tooEarly(b.task) ? store.earlyTitle(b.task) : undefined}
                onclick={() => store.toggleDone(b.task.id, date)}
                label="Complete {b.task.title}" />
            </span>
            <button
              class="body"
              use:hovercard={b.task.checklist.length ? '' : b.task.id}
              title={b.task.checklist.length ? `${b.task.title} · ${b.entry.start_time}–${hhmm(Math.min(b.start + b.dur, 1440))}` : undefined}
              onclick={() => Date.now() - heldAt > 800 && (ui.editing = b.task.id)}>
              <span class="title">{#if clashes.has(b.entry.id)}<span class="warn" aria-label="Overlaps">⚠</span> {/if}{b.task.title}</span>
              <span class="time">{b.entry.start_time}–{hhmm(Math.min(b.start + b.dur, 1440))} · {fmtMinutes(b.dur)}</span>
            </button>
            {#if b.task.checklist.length}
              {@const n = b.task.checklist.filter((i) => i.done).length}
              <button
                class="steps"
                class:all={n === b.task.checklist.length}
                data-nodrag
                aria-haspopup="dialog"
                aria-expanded={pop?.taskId === b.task.id}
                aria-label="Checklist of {b.task.title}: {n} of {b.task.checklist.length} done"
                onclick={(e) => {
                  if (pop?.taskId === b.task.id && pop.focus) closePop()
                  else openPop(b.task.id, (e.currentTarget as HTMLElement).closest('.block') as HTMLElement, true)
                }}><Icon name="checklist" size={11} />{n}/{b.task.checklist.length}</button>
            {/if}
            <button data-nodrag class="edit" aria-label="Edit {b.task.title}" title="Edit" onclick={() => (ui.editing = b.task.id)}
              ><Icon name="edit" size={13} /></button>
            {#if b.task.status === 'open' && b.dur >= 45}
              <div
                class="resize top"
                data-nodrag
                role="slider"
                tabindex="0"
                aria-label="Start of {b.task.title}"
                aria-valuenow={b.start}
                aria-valuetext={hhmm(b.start)}
                onpointerdown={(e) => startResize(e, b, 'start')}
                onkeydown={(e) => {
                  if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
                  e.preventDefault()
                  const r = resizeStart({ start: b.start, end: b.start + b.dur }, e.key === 'ArrowDown' ? SNAP : -SNAP)
                  store.updateEntry(b.entry.id, { start_time: hhmm(r.start), duration_min: r.end - r.start })
                }}>
              </div>
            {/if}
            {#if b.task.status === 'open'}
              <div
                class="resize"
                data-nodrag
                role="slider"
                tabindex="0"
                aria-label="Duration of {b.task.title}"
                aria-valuenow={b.dur}
                aria-valuemin={SNAP}
                aria-valuemax={1440}
                aria-valuetext={fmtMinutes(b.dur)}
                onpointerdown={(e) => startResize(e, b, 'end')}
                onkeydown={(e) => resizeKey(e, b)}>
              </div>
            {/if}
          </div>
        {/each}
      </div>
      {#if draft}
        {@const d = draft}
        <form
          class="draft card"
          style:top="{d.end > DAY - 120 ? Math.max(0, d.start * PX - 96) : d.end * PX + 4}px"
          onsubmit={addDraftTask}>
          <input type="text" onkeydown={(e) => e.key === 'Escape' && (draft = null)} bind:value={draftTitle} maxlength="500" placeholder="What at {hhmm(d.start)}–{hhmm(d.end)}?" aria-label="Title" use:focusNow />
          <div class="draft-acts">
            <button class="btn small primary" type="submit" disabled={!draftTitle.trim()}>Add task</button>
            <button class="btn small" type="button" onclick={addDraftBlock} title="A time block for this range, e.g. Deep work">Time block</button>
            <button class="icon-btn" type="button" aria-label="Cancel" onclick={() => (draft = null)}><Icon name="x" size={14} /></button>
          </div>
        </form>
      {/if}
      {#each markers as m (m.id)}
        <button class="checkback" style:top="{toMin(m.time) * PX}px" onclick={() => (ui.editing = m.id)} title="Check back on “{m.title}” at {m.time}">
          <span><Icon name="hourglass" size={10} /> {m.time} {m.title}</span>
        </button>
      {/each}
      {#if nowMin !== null}
        <div class="now" style:top="{nowMin * PX}px"><span>{now}</span></div>
      {/if}
    </div>
  </div>
</div>

{#if pop}
  <ChecklistPopover
    taskId={pop.taskId}
    anchor={pop.anchor}
    focus={pop.focus}
    onclose={closePop}
    onpointerenter={() => clearTimeout(hoverTimer)}
    onpointerleave={hoverOut} />
{/if}
{#if editingBlock}<BlockSheet id={editingBlock} onclose={() => (editingBlock = null)} />{/if}

<style>
  .bands {
    position: absolute;
    inset: 0 8px 0 48px;
    pointer-events: none;
  }
  .band {
    position: absolute;
    left: 0;
    right: 0;
    background: color-mix(in srgb, var(--accent) 6%, transparent);
    border-left: 3px dashed color-mix(in srgb, var(--accent) 45%, transparent);
    border-radius: 4px;
  }
  .band.clash {
    border-left-color: var(--danger);
  }
  .band-label {
    pointer-events: auto;
    position: absolute;
    right: 4px;
    top: 2px;
    max-width: 45%;
    font-size: 11px;
    font-weight: 600;
    color: var(--accent);
    background: var(--surface);
    border-radius: 999px;
    padding: 1px 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: grab;
    touch-action: none;
    z-index: 2;
  }
  .band-resize {
    pointer-events: auto;
    position: absolute;
    right: 4px;
    bottom: 0;
    width: 36px;
    height: 8px;
    cursor: ns-resize;
    touch-action: none;
    z-index: 2;
  }
  .band-resize::after {
    content: '';
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: 2px;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 50%, transparent);
  }
  .block.clash,
  .event.clash {
    outline: 2px solid var(--danger);
    outline-offset: -2px;
  }
  .warn {
    color: var(--danger);
  }
  .timeline {
    overflow: hidden;
  }
  .scroller {
    max-height: min(34vh, 320px);
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  :global(.time-col) .scroller {
    max-height: calc(100dvh - 140px);
  }
  .grid {
    position: relative;
  }
  .hour {
    position: absolute;
    left: 0;
    right: 0;
    border-top: 1px solid var(--border);
    height: 0;
  }
  .hour span {
    position: absolute;
    left: 8px;
    top: 2px;
    font-size: 11px;
    color: var(--faint);
    font-variant-numeric: tabular-nums;
  }
  .lanes {
    position: absolute;
    inset: 0 8px 0 52px;
  }
  .block {
    position: absolute;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 8px;
    background: var(--accent-soft);
    border-left: 3px solid var(--accent);
    overflow: hidden;
    cursor: grab;
    font-size: 13px;
    touch-action: auto;
  }
  /* Calendar events: fixed, read-only, in the calendar's colour. */
  .event {
    position: absolute;
    display: flex;
    flex-direction: column;
    padding: 4px 8px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--cal) 16%, var(--surface));
    border-left: 3px solid var(--cal);
    overflow: hidden;
    font-size: 13px;
    cursor: pointer;
    text-align: left;
  }
  .event:hover {
    background: color-mix(in srgb, var(--cal) 24%, var(--surface));
  }
  .event .todos {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-left: 4px;
    padding: 0 5px;
    border-radius: 8px;
    font-size: 11px;
    font-weight: 600;
    background: var(--surface);
    color: var(--muted);
  }
  .event .todos.all {
    color: var(--ok, #15803d);
  }
  .event .proj i {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 3px;
  }
  .event.free {
    background: repeating-linear-gradient(
      135deg,
      color-mix(in srgb, var(--cal) 10%, var(--surface)) 0 6px,
      var(--surface) 6px 12px
    );
  }
  .block.done {
    opacity: 0.55;
    cursor: default;
  }
  .block.done .title {
    text-decoration: line-through;
  }
  .chk {
    display: contents;
  }
  .chk :global(.check) {
    width: 18px;
    height: 18px;
    margin-top: 1px;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    text-align: left;
    cursor: inherit;
  }
  .short .time {
    display: none;
  }
  .title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .time {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .edit {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 22px;
    border-radius: 6px;
    color: var(--muted);
  }
  .edit:hover {
    background: var(--surface);
    color: var(--text);
  }
  .steps {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 5px;
    border-radius: 8px;
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    background: var(--surface);
    color: var(--muted);
  }
  .steps.all {
    color: var(--ok, #15803d);
  }
  /* On the second line, so the title keeps the whole first line; short blocks have one. */
  .block:not(.short) .steps {
    position: absolute;
    right: 6px;
    top: 21px;
  }
  .block.has-steps:not(.short) .time {
    padding-right: 40px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .resize {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 8px;
    cursor: ns-resize;
    touch-action: none;
  }
  .resize::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: 2px;
    width: 24px;
    height: 3px;
    margin-left: -12px;
    border-radius: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 120ms;
  }
  .block:hover .resize::after,
  .resize:focus-visible::after {
    opacity: 0.6;
  }
  .resize.top,
  .band-resize.top {
    top: 0;
    bottom: auto;
  }
  /* The label sits at the top right. */
  .band-resize.top {
    right: auto;
    left: 8px;
  }
  .resize.top::after,
  .band-resize.top::after {
    top: 2px;
    bottom: auto;
  }
  .preview.drawn {
    z-index: 4;
  }
  .draft {
    position: absolute;
    left: 52px;
    right: 8px;
    z-index: 6;
    padding: 8px;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .draft-acts {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .draft-acts .icon-btn {
    margin-left: auto;
  }
  /* Touch (D-118): finger-sized edge handles, always visible; no text selection on hold. */
  @media (pointer: coarse) {
    .grid {
      -webkit-user-select: none;
      user-select: none;
      -webkit-touch-callout: none;
    }
    .resize {
      left: 50%;
      right: auto;
      width: 56px;
      margin-left: -28px;
      height: 18px;
      z-index: 3;
    }
    .resize::after {
      opacity: 0.6;
      bottom: 3px;
      width: 32px;
      margin-left: -16px;
    }
    .resize.top::after {
      top: 3px;
    }
    .band-resize {
      height: 18px;
      width: 56px;
    }
  }
  .preview {
    position: absolute;
    left: 0;
    right: 0;
    border-radius: 8px;
    border: 2px dashed var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--accent);
    font-size: 12px;
    font-weight: 700;
    padding: 2px 8px;
    pointer-events: none;
    z-index: 2;
  }
  .now {
    position: absolute;
    left: 48px;
    right: 0;
    border-top: 2px solid var(--danger);
    z-index: 3;
    pointer-events: none;
  }
  .checkback {
    position: absolute;
    left: 48px;
    right: 0;
    height: 0;
    padding: 0;
    border-top: 2px dashed var(--warn);
    z-index: 2;
  }
  .checkback span {
    position: absolute;
    left: 4px;
    top: -9px;
    max-width: calc(100% - 60px);
    display: inline-flex;
    align-items: center;
    gap: 3px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 10px;
    font-weight: 700;
    background: var(--warn-soft);
    color: var(--warn);
    border-radius: 999px;
    padding: 1px 6px;
  }
  /* Label at the right end, clear of the hour numbers on the left. */
  .now span {
    position: absolute;
    right: 4px;
    top: -9px;
    font-size: 10px;
    font-weight: 700;
    background: var(--danger);
    color: #fff;
    border-radius: 999px;
    padding: 1px 5px;
  }
</style>
