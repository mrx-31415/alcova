import { api } from './api'
import { GUIDES, type Help } from './guides'
import { app } from './state.svelte'
/** What is shown on the real page: a look around, or how one page works. -1 is off, 0 asks whether one wants the look around, and then each stop. */
export const tour = $state<{ at: number; of: 'look' | Help; /** The page it is on. It ends with that */ page: string; /** Also what isn't on the page now is told */ all: boolean; /** Something is being pressed on the way to the next stop */ busy: boolean }>({ at: -1, of: 'look', page: 'scenes', all: false, busy: false })
const begin = (of: 'look' | Help, at = 1, all = false) => { Object.assign(tour, { at, of, all, page: app.page, busy: false }) }
/** Goes there first, unless it is there. */
function on(to: string, then: () => void) {
  app.panel = false
  if (location.hash === to) then()
  else { addEventListener('hashchange', then, { once: true }); location.hash = to }
}
/** The look around, from anywhere. It walks through the scenes page. */
export function startTour(at = 1) { if (app.page === 'scenes') { app.panel = false; begin('look', at) } else on('#/scenes', () => begin('look', at)) }
const helped = () => ((app.me?.settings as Record<string, unknown> | undefined)?.helped ?? {}) as Partial<Record<Help, boolean>>
/** Whether the help for this page is still to be offered. It is once per person, on whichever device. */
export const unhelped = (of: Help) => !!app.me && !helped()[of]
export function offered(of: Help) {
  if (!unhelped(of)) return
  app.me!.settings = { ...(app.me!.settings as object), helped: { ...helped(), [of]: true } } as unknown as NonNullable<typeof app.me>['settings']
  // If it can't be kept, it is only offered once more.
  api.patch('/me', { settings: { helped: { [of]: true } } }).catch(() => {})
}
/** Something that is lit was used, in an example: that is the next step. */
export const tried = () => { if (tour.at > 0 && !tour.busy) tour.at++ }
/** On the page it is about. */
export function startHelp(of: Help) { offered(of); begin(of) }
/** From anywhere, and all of it, whatever the page has now. */
export async function readHelp(of: Help) {
  offered(of)
  on(await GUIDES[of].open(), () => { if (of === 'filters' && !matchMedia('(min-width:1080px)').matches) app.panel = true; begin(of, 1, true) })
}
