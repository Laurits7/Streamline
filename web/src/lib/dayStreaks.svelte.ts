// Day streaks from the server (D-124): days the next day was planned ahead, and days
// everything planned got done. Fetched when first used and again shortly after a task
// or a day plan changes.
import { api } from './api/client'
import type { DayStreaks } from './api/types/DayStreaks'
import { store } from './store.svelte'

class DayStreakState {
  value = $state<DayStreaks | null>(null)
  #started = false

  /** Start following (call from a component; cheap to call again). */
  use() {
    if (this.#started) return
    this.#started = true
    let timer: ReturnType<typeof setTimeout> | undefined
    $effect.root(() => {
      $effect(() => {
        for (const t of store.tasks.values()) void t.status
        for (const p of store.dayPlans.values()) void p.status
        void store.entries.size
        void store.today
        clearTimeout(timer)
        timer = setTimeout(async () => {
          try {
            this.value = await api.get<DayStreaks>('/day-streaks')
          } catch {
            /* offline: keep what we had */
          }
        }, 400)
      })
    })
  }
}

export const dayStreaks = new DayStreakState()
