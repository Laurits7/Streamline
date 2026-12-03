// The hover card (D-119): a task's main facts after resting the mouse on it for a moment.
// Mouse only: on touch, a long-press already drags a row or opens a timeline item's
// checklist, and a tap opens the task's page.

const SHOW_MS = 450
const HIDE_MS = 120

export const hover = $state<{ taskId: string | null; anchor: HTMLElement | null }>({ taskId: null, anchor: null })

let timer: ReturnType<typeof setTimeout> | undefined

export function hideCard() {
  clearTimeout(timer)
  hover.taskId = null
  hover.anchor = null
}

/** `use:hovercard={task.id}` on whatever shows a task. */
export function hovercard(node: HTMLElement, taskId: string) {
  let id = taskId
  const enter = (e: PointerEvent) => {
    if (!id || e.pointerType !== 'mouse' || e.buttons) return
    clearTimeout(timer)
    timer = setTimeout(() => {
      hover.taskId = id
      hover.anchor = node
    }, SHOW_MS)
  }
  const leave = () => {
    clearTimeout(timer)
    timer = setTimeout(hideCard, HIDE_MS)
  }
  node.addEventListener('pointerenter', enter)
  node.addEventListener('pointerleave', leave)
  node.addEventListener('pointerdown', hideCard)
  return {
    update(next: string) {
      id = next
    },
    destroy() {
      node.removeEventListener('pointerenter', enter)
      node.removeEventListener('pointerleave', leave)
      node.removeEventListener('pointerdown', hideCard)
      if (hover.anchor === node) hideCard()
    },
  }
}

/** The start of a task's notes for the card: first lines, cut at a word. */
export function notesPreview(notes: string, max = 160): string {
  const flat = notes.replace(/\s+/g, ' ').trim()
  if (flat.length <= max) return flat
  const cut = flat.slice(0, max)
  const space = cut.lastIndexOf(' ')
  return (space > max * 0.6 ? cut.slice(0, space) : cut).replace(/[\s.,;:]+$/, '') + '…'
}

type Rect = { left: number; top: number; width: number; height: number }
type Size = { width: number; height: number }
const M = 8

/**
 * Where the card goes for a wide anchor (a full-width row): just below it, lined up a
 * little in from its left edge, or above it when there's no room below; kept on screen.
 */
export function placeBelow(anchor: Rect, card: Size, view: Size): { top: number; left: number } {
  const left = Math.round(Math.max(M, Math.min(anchor.left + 24, view.width - card.width - M)))
  const below = anchor.top + anchor.height + 4
  if (below + card.height + M <= view.height) return { top: Math.round(below), left }
  const above = anchor.top - 4 - card.height
  return { top: Math.round(Math.max(M, above)), left }
}
