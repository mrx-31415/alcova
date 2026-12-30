import { api } from './api'
import { app } from './state.svelte'
/** The notice of the last run that found details, once someone closed it: per person, on whichever device. The next run shows its own. */
export type Notice = 'scenes' | 'performers' | 'brings'
type Kept = Partial<Record<Notice, number>>
const kept = () => ((app.me?.settings as Record<string, unknown> | undefined)?.closed ?? {}) as Kept
/** Also for a run before the one that was closed, which is the last again when that is undone. */
export const closed = (of: Notice, run: number) => run <= (kept()[of] ?? 0)
export function close(of: Notice, run: number) {
  if (!app.me || closed(of, run)) return
  app.me.settings = { ...(app.me.settings as object), closed: { ...kept(), [of]: run } } as unknown as typeof app.me.settings
  // If it can't be kept, it is back the next time.
  api.patch('/me', { settings: { closed: { [of]: run } } }).catch(() => {})
}
/** Browsers kept this themselves before: what was closed in this one stays closed, and is now known everywhere. */
const OLD = 'alcova.closed-runs'
export function carry(of: Notice, run: number | undefined) {
  if (run === undefined) return
  try { if ((JSON.parse(localStorage[OLD] ?? '[]') as number[]).includes(run)) close(of, run) } catch { /* Then it is closed once more */ }
}
