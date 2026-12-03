import { describe, expect, it } from 'vitest'
import { afterPush, canBack, canForward } from './history'

describe('history position', () => {
  it('starts with nowhere to go', () => {
    expect(canBack({ idx: 0, max: 0 })).toBe(false)
    expect(canForward({ idx: 0, max: 0 })).toBe(false)
  })
  it('can go back after a push, and forward after going back', () => {
    const p = afterPush(afterPush({ idx: 0, max: 0 }))
    expect(p).toEqual({ idx: 2, max: 2 })
    expect(canBack(p)).toBe(true)
    expect(canForward(p)).toBe(false)
    expect(canForward({ idx: 1, max: 2 })).toBe(true)
  })
  it('drops the pages ahead when a new page is opened after going back', () => {
    expect(afterPush({ idx: 1, max: 4 })).toEqual({ idx: 2, max: 2 })
  })
})
