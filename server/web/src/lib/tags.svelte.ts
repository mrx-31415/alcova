import { api, type Schemas } from './api'
import { none as nothing, type Choice } from './filter'
import { fitting, none, type TagChoice } from './tag-filter'
/** The tags, loaded once and kept, and how their page is shown: kept for the visit. */
const KEPT = 'alcova.tags'
type Look = { view: 'groups' | 'tree'; sort: string; /** Turned around from how this order usually goes; left out if not */ desc?: boolean; q: string; group: string; open: (number | string)[]; bycat: boolean; /** What a scene with it has to fit */ scene: Choice } & TagChoice
const was: Partial<Look> = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
export const look = $state<Look>({ view: was.view ?? 'groups', sort: was.sort ?? 'scenes', desc: was.desc, q: '', group: was.group ?? '', cats: was.cats ?? [], only: was.only ?? [], under: was.under ?? [], above: was.above ?? [], uses: was.uses ?? {}, open: was.open ?? [], bycat: was.bycat ?? true, scene: was.scene ?? nothing() })
export const keep = () => { sessionStorage[KEPT] = JSON.stringify({ ...look, q: '' }) }
export const SORTS: [string, string][] = [['scenes', 'Most scenes'], ['total', 'Most with those below'], ['moments', 'Most moments'], ['name', 'Name']]
export const store = $state<{ all: Schemas['Tags'] | null; /** The last thing done, to undo */ done: { run: number | null; said: string } | null }>({ all: null, done: null })
export async function load(fresh = false) { if (!store.all || fresh) store.all = await api.get<Schemas['Tags']>('/tags'); return store.all }
/** StashDB's groups of categories, in its order; your own categories after them. */
export const GROUPS: Record<string, string> = { PEOPLE: 'People', SCENE: 'Scene', ACTION: 'Action' }
export const byId = () => new Map((store.all?.tags ?? []).map(t => [t.id, t]))
type Tag = Schemas['TagCard']
export const said = (t: Tag, q: string) => !q || t.name.toLowerCase().includes(q) || t.aliases.some(a => a.toLowerCase().includes(q))
/** The tags the choices let through. `inside` are those the scenes that fit have, if any were asked for. */
export const chosen = (inside: Set<number> | null = null) => { const q = look.q.trim().toLowerCase(); return fitting(store.all?.tags ?? [], look).filter(t => said(t, q) && (!inside || inside.has(t.id))) }
/** The few tags that go with what is typed: the same name first, then those that start with it, then the most used. */
export function guess(typed: string, not: number[] = [], most = 8): Tag[] {
  const q = typed.trim().toLowerCase(), rank = (n: string) => (n.toLowerCase() === q ? 0 : n.toLowerCase().startsWith(q) ? 1 : 2)
  return q ? (store.all?.tags ?? []).filter(t => !not.includes(t.id) && said(t, q)).sort((a, b) => rank(a.name) - rank(b.name) || b.total - a.total).slice(0, most) : []
}
const usual = () => look.sort !== 'name'
export const descending = () => look.desc ?? usual()
export const reverse = () => { const d = !descending(); look.desc = d === usual() ? undefined : d; keep() }
/** Those with as many go by name, whichever way the order goes. */
export const order = (a: Tag, b: Tag) => {
  const k = look.sort as 'scenes', way = descending() ? -1 : 1
  return look.sort === 'name' ? way * a.name.localeCompare(b.name) : way * (a[k] - b[k]) || a.name.localeCompare(b.name)
}
export const clear = () => { Object.assign(look, none(), { scene: nothing() }); keep() }
// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
