/** How the list of performers is shown: kept for the visit, so going to someone and back finds it as it was. */
const KEPT = 'alcova.people'
export type Range = { from?: number; to?: number }
/** The detail filters, as `/performers/query` takes them. */
export type Details = Partial<Record<'age' | 'height_cm' | 'weight_kg' | 'bust' | 'cup' | 'waist' | 'hips' | 'scenes' | 'rating' | 'active', Range>
  & Record<'breast_type' | 'breasts' | 'butt' | 'shape' | 'build' | 'hair' | 'eyes' | 'ethnicity' | 'country', string[]>
  & Record<'tags', number[]> & Record<'tattoos' | 'piercings' | 'alive' | 'linked' | 'photo', boolean>>
type People = { q: string; sort: string; desc?: boolean; loved: boolean; /** Genders to show; null follows my setting */ who: string[] | null; f: Details }
const was: Partial<People> = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
export const people = $state<People>({ q: was.q ?? '', sort: was.sort ?? 'scenes', desc: was.desc, loved: was.loved ?? false, who: was.who ?? null, f: was.f ?? {} })
export const keep = () => { sessionStorage[KEPT] = JSON.stringify(people) }
export const SORTS: [string, string][] = [['scenes', 'Scenes'], ['name', 'Name'], ['rating', 'Rating'], ['age', 'Age'], ['height', 'Height'], ['added', 'Added']]
const set = (v: unknown) => v != null && (Array.isArray(v) ? v.length > 0 : typeof v === 'object' ? Object.values(v as object).some(x => x != null) : true)
/** How many choices differ from the start, for the number on the Filter button. */
export const picked = () => (people.loved ? 1 : 0) + (people.who ? 1 : 0) + Object.values(people.f).filter(set).length
export const has = (...k: (keyof Details)[]) => k.some(k => set(people.f[k]))
/** The question for the server. */
export const body = () => ({ q: people.q.trim(), sort: people.sort, desc: people.desc, favorites: people.loved, ...(people.who ? { gender: people.who.length ? people.who : ['NONE'] } : {}), ...Object.fromEntries(Object.entries(people.f).filter(([, v]) => set(v))) })

// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
