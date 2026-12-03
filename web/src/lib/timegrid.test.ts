import { describe, expect, it } from 'vitest'
import { drawRange, endTime, moveRange, resizeEnd, resizeStart, snap } from './timegrid'

describe('timeline maths (D-118)', () => {
  it('snaps to 15 minutes', () => {
    expect(snap(7)).toBe(0)
    expect(snap(8)).toBe(15)
    expect(snap(-8)).toBe(-15)
  })
  it('moves a range within the day', () => {
    expect(moveRange({ start: 600, end: 660 }, 31)).toEqual({ start: 630, end: 690 })
    expect(moveRange({ start: 60, end: 120 }, -300)).toEqual({ start: 0, end: 60 })
    expect(moveRange({ start: 1380, end: 1440 }, 60)).toEqual({ start: 1380, end: 1440 })
  })
  it('drags the end', () => {
    expect(resizeEnd({ start: 600, end: 630 }, 44)).toEqual({ start: 600, end: 675 })
    expect(resizeEnd({ start: 600, end: 630 }, -60)).toEqual({ start: 600, end: 615 })
    expect(resizeEnd({ start: 1400, end: 1425 }, 120)).toEqual({ start: 1400, end: 1440 })
  })
  it('drags the start, keeping the end', () => {
    expect(resizeStart({ start: 600, end: 660 }, -30)).toEqual({ start: 570, end: 660 })
    expect(resizeStart({ start: 600, end: 660 }, 90)).toEqual({ start: 645, end: 660 })
    expect(resizeStart({ start: 30, end: 60 }, -90)).toEqual({ start: 0, end: 60 })
  })
  it('draws a range either way, at least one step', () => {
    expect(drawRange(605, 668)).toEqual({ start: 600, end: 675 })
    expect(drawRange(668, 605)).toEqual({ start: 600, end: 675 })
    expect(drawRange(600, 603)).toEqual({ start: 600, end: 615 })
    expect(drawRange(1435, 1500)).toEqual({ start: 1425, end: 1440 })
    expect(drawRange(-20, 10)).toEqual({ start: 0, end: 15 })
  })
  it('stores the end of the day as 23:59', () => {
    expect(endTime(1440)).toBe('23:59')
    expect(endTime(615)).toBe('10:15')
  })
})
