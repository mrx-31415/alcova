import { api, type Schemas } from './api'
import { fitting, none, type TagChoice } from './tag-filter'
/** The tags, loaded once and kept, and how their page is shown: kept for the visit. */
const KEPT = 'alcova.tags'
type Look = { view: 'groups' | 'tree'; sort: string; q: string; group: string; open: (number | string)[]; bycat: boolean } & TagChoice
const was: Partial<Look> = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
export const look = $state<Look>({ view: was.view ?? 'groups', sort: was.sort ?? 'scenes', q: '', group: was.group ?? '', cats: was.cats ?? [], only: was.only ?? [], under: was.under ?? [], above: was.above ?? [], uses: was.uses ?? {}, open: was.open ?? [], bycat: was.bycat ?? true })
export const keep = () => { sessionStorage[KEPT] = JSON.stringify({ ...look, q: '' }) }
export const SORTS: [string, string][] = [['scenes', 'Most scenes'], ['total', 'Most with those below'], ['moments', 'Most moments'], ['name', 'Name']]
export const store = $state<{ all: Schemas['Tags'] | null; /** The last thing done, to undo */ done: { run: number | null; said: string } | null }>({ all: null, done: null })
export async function load(fresh = false) { if (!store.all || fresh) store.all = await api.get<Schemas['Tags']>('/tags'); return store.all }
/** StashDB's groups of categories, in its order; your own categories after them. */
export const GROUPS: Record<string, string> = { PEOPLE: 'People', SCENE: 'Scene', ACTION: 'Action' }
export const byId = () => new Map((store.all?.tags ?? []).map(t => [t.id, t]))
type Tag = Schemas['TagCard']
export const said = (t: Tag, q: string) => !q || t.name.toLowerCase().includes(q) || t.aliases.some(a => a.toLowerCase().includes(q))
/** The tags the choices let through. */
export const chosen = () => { const q = look.q.trim().toLowerCase(); return fitting(store.all?.tags ?? [], look).filter(t => said(t, q)) }
export const order = (a: Tag, b: Tag) => look.sort === 'name' ? a.name.localeCompare(b.name) : (b[look.sort as 'scenes'] - a[look.sort as 'scenes']) || a.name.localeCompare(b.name)
export const clear = () => { Object.assign(look, none()); keep() }
// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
