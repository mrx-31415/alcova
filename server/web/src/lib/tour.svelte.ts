import { api } from './api'
import { app } from './state.svelte'
/** What can be shown on the real page: a look around, or how one page works. */
export type Guide = 'look' | 'matching'
/** -1 is off, 0 asks whether one wants the look around, and then each stop. */
export const tour = $state<{ at: number; of: Guide }>({ at: -1, of: 'look' })
/** The look around, from anywhere. It walks through the scenes page. */
export function startTour(at = 1) {
  app.panel = false; tour.of = 'look'
  if (app.page === 'scenes') { tour.at = at; return }
  addEventListener('hashchange', () => { tour.at = at }, { once: true }); location.hash = '#/scenes'
}
const helped = () => ((app.me?.settings as Record<string, unknown> | undefined)?.helped ?? {}) as Partial<Record<Guide, boolean>>
/** Whether the help for this page is still to be offered. It is once per person, on whichever device. */
export const unhelped = (of: Guide) => !!app.me && !helped()[of]
export function offered(of: Guide) {
  if (!unhelped(of)) return
  app.me!.settings = { ...(app.me!.settings as object), helped: { ...helped(), [of]: true } } as unknown as NonNullable<typeof app.me>['settings']
  // If it can't be kept, it is only offered once more.
  api.patch('/me', { settings: { helped: { [of]: true } } }).catch(() => {})
}
export function startHelp(of: Guide) { offered(of); tour.of = of; tour.at = 1 }
