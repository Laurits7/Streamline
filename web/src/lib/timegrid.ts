// Time maths of the day timeline (D-118): moving, resizing and drawing ranges in
// 15-minute steps, kept within the day. All values are minutes after midnight.

export const SNAP = 15
export const DAY = 24 * 60

export const toMin = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3, 5))
export const hhmm = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v))
/** Nearest step. */
export const snap = (m: number) => Math.round(m / SNAP) * SNAP

export type Range = { start: number; end: number }

/** A range moved by `delta` minutes (snapped), keeping its length and staying in the day. */
export function moveRange(r: Range, delta: number): Range {
  const len = r.end - r.start
  const start = clamp(r.start + snap(delta), 0, DAY - len)
  return { start, end: start + len }
}

/** The end dragged by `delta`: at least one step long, at most the end of the day. */
export function resizeEnd(r: Range, delta: number): Range {
  return { start: r.start, end: clamp(r.end + snap(delta), r.start + SNAP, DAY) }
}

/** The start dragged by `delta` (the end stays): at least one step long, not before midnight. */
export function resizeStart(r: Range, delta: number): Range {
  return { start: clamp(r.start + snap(delta), 0, r.end - SNAP), end: r.end }
}

/**
 * The range drawn between two points (in either direction): from the step at or before
 * the earlier one to the step at or after the later one, at least one step long.
 */
export function drawRange(a: number, b: number): Range {
  const lo = clamp(Math.min(a, b), 0, DAY)
  const hi = clamp(Math.max(a, b), 0, DAY)
  let start = Math.floor(lo / SNAP) * SNAP
  let end = Math.ceil(hi / SNAP) * SNAP
  if (end - start < SNAP) end = start + SNAP
  if (end > DAY) {
    end = DAY
    start = DAY - SNAP
  }
  return { start, end }
}

/** End time to store: the last minute of the day is 23:59 (times can't be 24:00). */
export const endTime = (m: number) => hhmm(Math.min(m, DAY - 1))
