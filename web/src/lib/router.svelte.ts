// Tiny history-API router. Routes are matched in App.svelte.
import { afterPush, canBack, canForward, type HistoryPos } from './history'

const MAX_KEY = 'streamline.historyMax'

function readMax(): number {
  try {
    return Number(sessionStorage.getItem(MAX_KEY)) || 0
  } catch {
    return 0
  }
}

class Router {
  path = $state(location.pathname)
  /** Where we are in this tab's history, for the back and forward buttons (14.1). */
  pos = $state<HistoryPos>({ idx: 0, max: 0 })
  canBack = $derived(canBack(this.pos))
  canForward = $derived(canForward(this.pos))

  constructor() {
    const idx = typeof history.state?.idx === 'number' ? history.state.idx : 0
    if (typeof history.state?.idx !== 'number') history.replaceState({ ...history.state, idx }, '')
    this.setPos({ idx, max: Math.max(idx, readMax()) })
  }

  setPos(pos: HistoryPos) {
    this.pos = pos
    try {
      sessionStorage.setItem(MAX_KEY, String(pos.max))
    } catch {
      /* private mode: the forward button just forgets after a reload */
    }
  }

  go(path: string, replace = false) {
    if (path === this.path) return
    if (replace) history.replaceState({ idx: this.pos.idx }, '', path)
    else {
      const pos = afterPush(this.pos)
      history.pushState({ idx: pos.idx }, '', path)
      this.setPos(pos)
    }
    this.path = path
    window.scrollTo(0, 0)
  }

  back() {
    if (this.canBack) history.back()
  }

  forward() {
    if (this.canForward) history.forward()
  }
}

export const router = new Router()

window.addEventListener('popstate', (e) => {
  router.path = location.pathname
  const idx = typeof e.state?.idx === 'number' ? e.state.idx : 0
  router.setPos({ idx, max: Math.max(idx, router.pos.max) })
})

// Intercept same-origin <a href="/..."> clicks so navigation stays client-side.
document.addEventListener('click', (e) => {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
  const a = (e.target as Element).closest?.('a')
  if (!a || a.target || a.hasAttribute('download')) return
  const href = a.getAttribute('href')
  if (!href || !href.startsWith('/') || href.startsWith('//') || href.startsWith('/api/')) return
  e.preventDefault()
  router.go(href)
})

export type Route =
  | { name: 'today' }
  | { name: 'day'; date: string }
  | { name: 'plan'; date: string }
  | { name: 'agenda'; start: string | null }
  | { name: 'week'; start: string | null }
  | { name: 'week-template' }
  | { name: 'inbox' }
  | { name: 'triage' }
  | { name: 'print'; date: string }
  | { name: 'reconcile'; token: string }
  | { name: 'join' }
  | { name: 'tasks' }
  | { name: 'routines' }
  | { name: 'chores' }
  | { name: 'occasions' }
  | { name: 'summary'; date: string | null }
  | { name: 'tracking'; date: string | null }
  | { name: 'trends' }
  | { name: 'goals' }
  | { name: 'rules' }
  | { name: 'review' }
  | { name: 'focus' }
  | { name: 'projects' }
  | { name: 'project'; id: string }
  | { name: 'task'; id: string }
  | { name: 'settings' }
  | { name: 'help' }
  | { name: 'notfound' }

export function match(path: string): Route {
  const p = path.replace(/\/+$/, '') || '/'
  if (p === '/') return { name: 'today' }
  let m
  if ((m = p.match(/^\/day\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'day', date: m[1] }
  if ((m = p.match(/^\/plan\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'plan', date: m[1] }
  if (p === '/agenda') return { name: 'agenda', start: null }
  if ((m = p.match(/^\/agenda\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'agenda', start: m[1] }
  if (p === '/week') return { name: 'week', start: null }
  if ((m = p.match(/^\/week\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'week', start: m[1] }
  if (p === '/week-template') return { name: 'week-template' }
  if (p === '/inbox') return { name: 'inbox' }
  if (p === '/inbox/process') return { name: 'triage' }
  if ((m = p.match(/^\/print\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'print', date: m[1] }
  if ((m = p.match(/^\/r\/([0-9A-Za-z_-]+)$/))) return { name: 'reconcile', token: m[1] }
  if (/^\/join\/[0-9A-Za-z_-]+$/.test(p)) return { name: 'join' }
  if (p === '/tasks') return { name: 'tasks' }
  if (p === '/routines') return { name: 'routines' }
  if (p === '/chores') return { name: 'chores' }
  if (p === '/occasions') return { name: 'occasions' }
  if (p === '/summary') return { name: 'summary', date: null }
  if ((m = p.match(/^\/summary\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'summary', date: m[1] }
  if (p === '/tracking') return { name: 'tracking', date: null }
  if ((m = p.match(/^\/tracking\/(\d{4}-\d{2}-\d{2})$/))) return { name: 'tracking', date: m[1] }
  if (p === '/trends') return { name: 'trends' }
  if (p === '/goals') return { name: 'goals' }
  if (p === '/rules') return { name: 'rules' }
  // The goals review is part of the weekly review now (10.4); its old address still works.
  if (p === '/review' || p === '/goals/review') return { name: 'review' }
  if (p === '/focus') return { name: 'focus' }
  if (p === '/projects') return { name: 'projects' }
  if ((m = p.match(/^\/projects\/([0-9A-Za-z]+)$/))) return { name: 'project', id: m[1] }
  if ((m = p.match(/^\/task\/([0-9A-Za-z]+)$/))) return { name: 'task', id: m[1] }
  if (p === '/settings') return { name: 'settings' }
  if (p === '/help') return { name: 'help' }
  return { name: 'notfound' }
}
