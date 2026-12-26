import { none as nothing, type Choice } from './filter'
import { none, type StudioChoice } from './studio-filter'
/** How the page of studios is shown: kept for the visit. */
const KEPT = 'alcova.studios'
type Look = { sort: 'scenes' | 'name'; /** What a scene of theirs has to fit */ scene: Choice } & StudioChoice
const was: Partial<Look> = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
export const look = $state<Look>({ sort: was.sort ?? 'scenes', only: was.only ?? [], uses: was.uses ?? {}, scene: was.scene ?? nothing() })
export const keep = () => { sessionStorage[KEPT] = JSON.stringify(look) }
export const clear = () => { Object.assign(look, none(), { scene: nothing() }); keep() }
// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
