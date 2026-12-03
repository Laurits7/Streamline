// Global UI state: which sheets are open.
import type { ChecklistItem } from './api/types/ChecklistItem'
import { match, router } from './router.svelte'

export type RoutineDraft = {
  title: string
  notes: string
  checklist: ChecklistItem[]
  estimate_min: number | null
  difficulty: number | null
  project_id: string | null
  place_id: string | null
  owner_group_id: string | null
  task_type_id: string | null
  onsaved?: (seriesId: string) => void
}

class Ui {
  /** Task shown in the sheet over the focus view, which a task page would leave. */
  sheetTask = $state<string | null>(null)
  /** Date for which the "pull in tasks" sheet is open. */
  pullFor = $state<string | null>(null)
  /** Routine being edited: an id, 'new', or null. */
  routine = $state<string | null>(null)
  /** What a new routine starts with (a chore being repeated, D-122), and what to do once saved. */
  routineDraft = $state<RoutineDraft | null>(null)
  /** Workflow template being edited ('new' or an id), or started. */
  workflow = $state<string | null>(null)
  startWorkflow = $state<string | null>(null)
  /** Calendar event (instance id) shown in the event sheet. */
  event = $state<string | null>(null)
  /** Step of the guided tour being shown, or null. */
  tour = $state<number | null>(null)
  /** The command palette (Ctrl+K) and the keyboard shortcut list (?) (10.2). */
  palette = $state(false)
  shortcuts = $state(false)

  /**
   * The task being viewed. Tasks open on their own page (`/task/<id>`, D-119), so
   * setting this navigates there and clearing it goes back; over the focus view they
   * open in a sheet instead.
   */
  get editing(): string | null {
    if (this.sheetTask) return this.sheetTask
    const r = match(router.path)
    return r.name === 'task' ? r.id : null
  }
  set editing(id: string | null) {
    const r = match(router.path)
    if (id === null) {
      if (this.sheetTask) this.sheetTask = null
      else if (r.name === 'task') router.canBack ? router.back() : router.go('/')
    } else if (r.name === 'focus') this.sheetTask = id
    else {
      // Close whatever sheet opened it (an event, the palette), then go to the page.
      this.event = null
      this.palette = false
      router.go(`/task/${id}`)
    }
  }
}

export const ui = new Ui()

// Collapsed projects in project trees (remembered in this browser only).
const KEY = 'sl.collapsed'
function load(): string[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '[]')
  } catch {
    return []
  }
}
export const collapsed = $state<{ ids: string[] }>({ ids: load() })
export function toggleCollapsed(id: string) {
  collapsed.ids = collapsed.ids.includes(id) ? collapsed.ids.filter((x) => x !== id) : [...collapsed.ids, id]
  try {
    localStorage.setItem(KEY, JSON.stringify(collapsed.ids))
  } catch {
    /* storage unavailable */
  }
}
export const isCollapsed = (id: string) => collapsed.ids.includes(id)
