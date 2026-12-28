import { app } from './state.svelte'
/** The quick tour: -1 is off, 0 asks whether one wants it, and then each stop. */
export const tour = $state({ at: -1 })
/** From anywhere. It walks through the scenes page. */
export function startTour(at = 1) {
  app.panel = false
  if (app.page === 'scenes') { tour.at = at; return }
  addEventListener('hashchange', () => { tour.at = at }, { once: true }); location.hash = '#/scenes'
}
