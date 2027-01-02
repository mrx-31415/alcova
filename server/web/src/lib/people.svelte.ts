import { tests } from './conditions'
import { filled, node, none, type Choice, type Cond } from './filter'
/** How the list of performers is shown: kept for the visit, so going to someone and back finds it as it was. */
const KEPT = 'alcova.people'
export type Range = { from?: number; to?: number }
/** The detail filters, as `/performers/query` takes them. */
export type Details = Partial<Record<'age' | 'photo_size' | 'height_cm' | 'weight_kg' | 'bust' | 'cup' | 'waist' | 'hips' | 'scenes' | 'rating' | 'sparks' | 'active', Range>
  & Record<'breast_type' | 'breasts' | 'butt' | 'shape' | 'build' | 'hair' | 'eyes' | 'ethnicity' | 'country' | 'missing', string[]>
  & Record<'custom', Cond[]> & Record<'tags', number[]> & Record<'tattoos' | 'piercings' | 'alive' | 'linked' | 'photo' | 'photo_size_unknown', boolean>>
type People = { q: string; sort: string; desc?: boolean; loved: boolean; /** Genders to show; null follows my setting */ who: string[] | null; f: Details; /** What a scene they are in has to fit */ scene: Choice }
const was: Partial<People> = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
export const people = $state<People>({ q: was.q ?? '', sort: was.sort ?? 'scenes', desc: was.desc, loved: was.loved ?? false, who: was.who ?? null, f: was.f ?? {}, scene: was.scene ?? none() })
export const keep = () => { sessionStorage[KEPT] = JSON.stringify(people) }
/** What can be missing, as `/performers/query` calls it. */
export const LACKS: [string, string][] = [['photo', 'Photo'], ['birthdate', 'Birthday'], ['database', 'Database link']]
export const SORTS: [string, string][] = [['scenes', 'Scenes'], ['name', 'Name'], ['rating', 'Rating'], ['sparks', 'Sparks'], ['age', 'Age'], ['height', 'Height'], ['photo_size', 'Photo size'], ['added', 'Added']]
const set = (v: unknown) => v != null && (Array.isArray(v) ? v.length > 0 : typeof v === 'object' ? Object.values(v as object).some(x => x != null) : true)
export const has = (...k: (keyof Details)[]) => k.some(k => set(people.f[k]))
/** The question for the server. */
export const body = () => ({ q: people.q.trim(), sort: people.sort, desc: people.desc, favorites: people.loved, ...(people.who ? { gender: people.who.length ? people.who : ['NONE'] } : {}), ...Object.fromEntries(Object.entries(people.f).filter(([, v]) => set(v))), ...(people.f.custom?.length ? { custom: tests(people.f.custom) } : {}), ...(filled(people.scene) ? { in_scenes: node(people.scene) as Record<string, never> } : {}) })

// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
