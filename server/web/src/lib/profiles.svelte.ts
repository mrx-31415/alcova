import { api, type Schemas } from './api'
import { toView, viewOf } from './mood'
import type { Draft } from './moods.svelte'
import { app } from './state.svelte'
export type Profile = Schemas['Profile']
const SAID = 'alcova.profile'
/** Everything on the page may be of the other one, so it starts again, with nothing of what was open. */
function restart() { sessionStorage.clear(); history.replaceState(null, '', '#/scenes'); location.reload() }
class Profiles {
  list = $state.raw<Profile[]>([]); current = $state<number | null>(null)
  /** Whether what they show can be chosen from the one this device is in: not within a limit, as not everything is there to choose from. */
  limits = $state(false); known = $state(false)
  constructor() {
    // Another tab of this browser is in the same one.
    addEventListener('storage', e => { if (e.key === SAID && app.me) restart() })
  }
  get now() { return this.list.find(p => p.id === this.current) ?? null }
  /** With one there is nothing to choose, and nothing says that there could be more. */
  get several() { return this.list.length > 1 }
  clear() { this.list = []; this.current = null; this.limits = this.known = false }
  async load() {
    const r = await api.get<Schemas['Profiles']>('/me/profiles')
    this.list = r.profiles; this.current = r.current; this.limits = r.limits; this.known = true
  }
  async use(id: number) { await api.put('/me/profile', { id }); localStorage[SAID] = String(Date.now()); restart() }
  async remove(id: number) { await api.delete('/me/profiles/' + id); await this.load() }
  async save(d: Draft, filter: unknown, body: { view: unknown }) {
    const p = d.profile!, shows = this.limits && d.id !== this.current, turned = d.id === this.current && p.edits !== this.now?.edits
    const all = { name: d.name.trim(), icon: d.icon ?? null, edits: p.edits, ...(shows ? { guesses: d.guesses, filter: filter ?? null, editor: filter ? body.view : null } : {}) }
    if (d.id == null) await api.post('/me/profiles', { ...all, copy: p.copy }); else await api.change('/me/profiles/' + d.id, all)
    await this.load(); return turned
  }
  draftOf(p: Profile): Draft {
    return { id: p.id, name: p.name, icon: p.icon ?? null, guesses: p.limit?.guesses ?? true, view: p.limit ? viewOf({ name: p.name, filter: p.limit.filter, editor: p.limit.editor }) : toView({ only: [], never: [] }), profile: { edits: p.edits, copy: false } }
  }
}
export const profiles = new Profiles()
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
