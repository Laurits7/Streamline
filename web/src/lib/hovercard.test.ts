import { describe, expect, it } from 'vitest'
import { notesPreview, placeBelow } from './hovercard.svelte'

describe('notesPreview', () => {
  it('keeps short notes and flattens whitespace', () => {
    expect(notesPreview('  Buy milk\n\nand  eggs ')).toBe('Buy milk and eggs')
  })
  it('cuts long notes at a word', () => {
    const p = notesPreview('one two three four five six seven', 20)
    expect(p).toBe('one two three four…')
  })
  it('cuts a single long word hard', () => {
    expect(notesPreview('a'.repeat(30), 10)).toBe('a'.repeat(10) + '…')
  })
})

describe('placeBelow', () => {
  const view = { width: 1000, height: 800 }
  const card = { width: 300, height: 120 }
  it('goes under a row, a little in from its left', () => {
    expect(placeBelow({ left: 300, top: 100, width: 600, height: 50 }, card, view)).toEqual({ top: 154, left: 324 })
  })
  it('goes above a row near the bottom', () => {
    expect(placeBelow({ left: 300, top: 700, width: 600, height: 50 }, card, view)).toEqual({ top: 576, left: 324 })
  })
  it('stays inside the right edge', () => {
    expect(placeBelow({ left: 900, top: 100, width: 90, height: 50 }, card, view).left).toBe(692)
  })
})
