// Routine streaks, next dates and progress from the server (D-123), shared by the
// Routines page, the routine sheet and task rows. Fetched when first used and again
// shortly after any task changes (completions move streaks).
import { api } from './api/client'
import type { Series } from './api/types/Series'
import type { SeriesStats } from './api/types/SeriesStats'
import { store } from './store.svelte'

class RoutineStats {
  byId = $state<Record<string, SeriesStats>>({})
  #started = false

  /** Start following (call from a component; cheap to call again). */
  use() {
    if (this.#started) return
    this.#started = true
    let timer: ReturnType<typeof setTimeout> | undefined
    $effect.root(() => {
      $effect(() => {
        void store.tasks.size
        for (const t of store.tasks.values()) void t.status
        clearTimeout(timer)
        timer = setTimeout(async () => {
          try {
            const list = await api.get<SeriesStats[]>('/series/stats')
            this.byId = Object.fromEntries(list.map((s) => [s.series_id, s]))
          } catch {
            /* offline: keep what we had */
          }
        }, 300)
      })
    })
  }
}

export const routineStats = new RoutineStats()

/** A chore carries on until done; a routine can be missed and has a streak (D-123). */
export function isChore(series: Series | undefined): boolean {
  return !!series && store.taskType(series.task_type_id)?.day_end_behavior === 'carry'
}
