import type { Schemas } from './api'
/** Interactive pages of plugins. What was chosen on one is kept in its address, so Back works and it can be kept. */
export type Values = Record<string, unknown>
export type Block = Schemas['ScreenBlock']
export type Time = Schemas['SceneTime']
export type Offer = { name: string; plugin: string; screen: string; set: string; icon: string }
/** Which of this app's icons stands for what a page or an action names. One a newer server knows is a plug. */
const ICONS: Record<Schemas['ScreenIcon'], string> = { alike: 'alike', label: 'label', history: 'history', heart: 'heart', moment: 'marker', scene: 'scenes', person: 'people', tag: 'tag', studio: 'studio', collection: 'collection', search: 'search', chart: 'chart', plus: 'plus', minus: 'minus', versus: 'versus' }
export const icon = (i: Schemas['ScreenIcon'] | null | undefined) => (i && ICONS[i]) || 'plug'
/** The blocks this app draws. The server turns others into one of these, or leaves them out. */
export const DRAWS = ['text', 'chosen', 'filter', 'choice', 'moments', 'scenes', 'pick', 'review', 'list', 'answers', 'exam', 'compare']
export const address = (plugin: string, screen: string, values: Values = {}) => `#/screen/${plugin}/${screen}${Object.keys(values).length ? '/' + encodeURIComponent(JSON.stringify(values)) : ''}`
/** What an address says was chosen. A broken one is as if nothing was. */
export function chosenIn(part: string | undefined): Values {
  if (!part) return {}
  try { const v = JSON.parse(decodeURIComponent(part)); return v && typeof v === 'object' && !Array.isArray(v) ? v : {} } catch { return {} }
}
/** What plugins offer to do with something in this place. */
export const offers = (all: Schemas['MyScreen'][] | undefined, place: Schemas['OfferPlace']): Offer[] =>
  (all ?? []).flatMap(s => s.offers.filter(o => o.places.includes(place)).map(o => ({ name: o.name, plugin: s.plugin, screen: s.id, set: o.set, icon: icon(s.icon) })))
/** A time as it is sent: the server needs no more than thousandths. */
export const at = (scene: number, from: number, to?: number | null): Time => ({ scene, at: Math.round(from * 1000) / 1000, ...(to != null && to > from ? { to: Math.round(to * 1000) / 1000 } : {}) })
export const opens = (o: Offer, t: Time) => address(o.plugin, o.screen, { [o.set]: [t] })
