// Position in this tab's history, so the app can show back and forward buttons (14.1).
// Browsers don't say whether there is a "forward", so each entry the app pushes carries
// its index and the highest index reached is remembered.

export type HistoryPos = { idx: number; max: number }

/** A new page: everything that was ahead of us is gone. */
export const afterPush = (p: HistoryPos): HistoryPos => ({ idx: p.idx + 1, max: p.idx + 1 })

export const canBack = (p: HistoryPos) => p.idx > 0

export const canForward = (p: HistoryPos) => p.idx < p.max
