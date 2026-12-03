// Chores (D-122): default tasks marked as chores, personal or for a group. The Chores
// page shows them by owner; quick-add marks them.

import type { TaskTemplate } from './api/types/TaskTemplate'

export type ChoreView = 'group' | 'personal' | 'all'

const byTitle = (a: TaskTemplate, b: TaskTemplate) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' })

/** The chores a view shows, by title: group (shared with a group), personal (just you), or all. */
export function choresFor(templates: Iterable<TaskTemplate>, view: ChoreView): TaskTemplate[] {
  return [...templates]
    .filter((t) => t.chore && (view === 'all' || (view === 'group') === !!t.owner_group_id))
    .sort(byTitle)
}

/** Who a chore is for, as shown next to it: the group's name, or "Personal". */
export function choreOwner(t: Pick<TaskTemplate, 'owner_group_id'>, groupName: (id: string) => string): { group: boolean; label: string } {
  return t.owner_group_id ? { group: true, label: groupName(t.owner_group_id) } : { group: false, label: 'Personal' }
}

type SeriesLink = { id: string; until: string | null; split_from: string | null; deleted_at: string | null }

/**
 * The routine repeating a chore today. Editing a routine "from a date on" ends it and
 * starts a new one (`split_from`), so follow those to the one still running; null once it
 * has ended or was deleted.
 */
export function currentRoutine<S extends SeriesLink>(seriesId: string | null, series: Map<string, S>, today: string): S | null {
  let s = seriesId ? series.get(seriesId) : undefined
  for (let hops = 0; s && hops < 50; hops++) {
    if (s.deleted_at) return null
    if (!s.until || s.until >= today) return s
    const id = s.id
    s = [...series.values()].find((x) => x.split_from === id && !x.deleted_at)
  }
  return null
}
