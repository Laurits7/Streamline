import { describe, expect, it } from 'vitest'
import type { TaskTemplate } from './api/types/TaskTemplate'
import { choreOwner, choresFor, currentRoutine } from './chores'

const tpl = (title: string, chore: boolean, group: string | null = null) =>
  ({ id: title, title, chore, owner_group_id: group, owner_user_id: group ? null : 'me', kinds: [], checklist: [] }) as unknown as TaskTemplate

describe('chores', () => {
  const all = [tpl('Wash dishes', true, 'home'), tpl('Pack bag', false), tpl('walk the dog', true), tpl('Bins out', true, 'home')]
  it('lists chores by owner, by title', () => {
    expect(choresFor(all, 'group').map((t) => t.title)).toEqual(['Bins out', 'Wash dishes'])
    expect(choresFor(all, 'personal').map((t) => t.title)).toEqual(['walk the dog'])
    expect(choresFor(all, 'all').map((t) => t.title)).toEqual(['Bins out', 'walk the dog', 'Wash dishes'])
  })
  it('names who a chore is for', () => {
    expect(choreOwner(all[0], () => 'Household')).toEqual({ group: true, label: 'Household' })
    expect(choreOwner(all[2], () => 'Household')).toEqual({ group: false, label: 'Personal' })
  })
})

describe('currentRoutine', () => {
  const s = (id: string, until: string | null, split_from: string | null = null, deleted_at: string | null = null) => ({ id, until, split_from, deleted_at })
  const today = '2026-12-03'
  it('follows edits to the routine still running', () => {
    const m = new Map([s('A', '2026-11-01'), s('B', '2026-12-01', 'A'), s('C', null, 'B')].map((x) => [x.id, x]))
    expect(currentRoutine('A', m, today)?.id).toBe('C')
    expect(currentRoutine('C', m, today)?.id).toBe('C')
  })
  it('is null when ended, deleted or missing', () => {
    const m = new Map([s('A', '2026-11-01'), s('D', null, null, '2026-12-01')].map((x) => [x.id, x]))
    expect(currentRoutine('A', m, today)).toBeNull()
    expect(currentRoutine('D', m, today)).toBeNull()
    expect(currentRoutine('X', m, today)).toBeNull()
    expect(currentRoutine(null, m, today)).toBeNull()
  })
})
