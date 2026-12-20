import { describe, expect, it } from 'vitest'
import type { Goal } from './api/types/Goal'
import type { HabitCheck } from './api/types/HabitCheck'
import { habitChain, habitStreaks, routineChain } from './habits'

const chk = (date: string, result: HabitCheck['result'], goal_id = 'g'): HabitCheck =>
  ({ id: date + goal_id, goal_id, user_id: 'u', date, result, note: '', created_at: '', updated_at: '', deleted_at: null, rev: 1 }) as HabitCheck

describe('habitStreaks', () => {
  const today = '2026-12-10'
  it('counts up to yesterday while today is unanswered', () => {
    const c = [chk('2026-12-07', 'yes'), chk('2026-12-08', 'yes'), chk('2026-12-09', 'yes')]
    expect(habitStreaks('g', c, today)).toEqual({ current: 3, best: 3 })
  })
  it('a no today ends the current streak but keeps the best', () => {
    const c = [chk('2026-12-08', 'yes'), chk('2026-12-09', 'yes'), chk('2026-12-10', 'no')]
    expect(habitStreaks('g', c, today)).toEqual({ current: 0, best: 2 })
  })
  it('partly and missing days break a run; other goals are ignored', () => {
    const c = [
      chk('2026-11-01', 'yes'), chk('2026-11-02', 'yes'), chk('2026-11-03', 'yes'), chk('2026-11-04', 'yes'),
      chk('2026-11-05', 'partly'), chk('2026-11-06', 'yes'),
      chk('2026-12-09', 'yes'), chk('2026-12-10', 'yes'), chk('2026-12-01', 'yes', 'other'),
    ]
    expect(habitStreaks('g', c, today)).toEqual({ current: 2, best: 4 })
  })
  it('runs across a month end', () => {
    const c = [chk('2026-11-29', 'yes'), chk('2026-11-30', 'yes'), chk('2026-12-01', 'yes')]
    expect(habitStreaks('g', c, '2026-12-02').current).toBe(3)
  })
})

describe('chains', () => {
  it('a habit: answers, unanswered days, today open, before the start none', () => {
    const goal = { id: 'g', start_date: '2026-12-08', target_date: null } as unknown as Goal
    const cells = habitChain(goal, [chk('2026-12-08', 'yes'), chk('2026-12-09', 'no')], '2026-12-11', 5)
    expect(cells.map((c) => c.state)).toEqual(['none', 'done', 'missed', 'unanswered', 'open'])
    expect(cells[4]!.date).toBe('2026-12-11')
  })
  it('a routine: rest days are none', () => {
    const cells = routineChain([{ date: '2026-12-09', outcome: 'done' }, { date: '2026-12-11', outcome: 'open' }], '2026-12-11', 3)
    expect(cells.map((c) => c.state)).toEqual(['done', 'none', 'open'])
  })
})
