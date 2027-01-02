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
  /** Whether they can be made and changed from the one this device is in. */
  manages = $state(false); known = $state(false)
  constructor() {
    // Another tab of this browser is in the same one.
    addEventListener('storage', e => { if (e.key === SAID && app.me) restart() })
  }
  get now() { return this.list.find(p => p.id === this.current) ?? null }
  /** With one there is nothing to choose, and nothing says that there could be more. */
  get several() { return this.list.length > 1 }
  clear() { this.list = []; this.current = null; this.manages = this.known = false }
  async load() {
    const r = await api.get<Schemas['Profiles']>('/me/profiles')
    this.list = r.profiles; this.current = r.current; this.manages = r.manages; this.known = true
  }
  async use(id: number) { await api.put('/me/profile', { id }); localStorage[SAID] = String(Date.now()); restart() }
  async remove(id: number) { await api.delete('/me/profiles/' + id); await this.load() }
  async save(d: Draft, filter: unknown, body: { view: unknown }) {
    const p = d.profile!, mine = d.id === this.current
    const all = { name: d.name.trim(), icon: d.icon ?? null, ...(mine ? {} : { guesses: d.guesses, filter: filter ?? null, editor: filter ? body.view : null, edits: p.edits }) }
    if (d.id == null) await api.post('/me/profiles', { ...all, copy: p.copy }); else await api.change('/me/profiles/' + d.id, all)
    await this.load()
  }
  draftOf(p: Profile): Draft {
    return { id: p.id, name: p.name, icon: p.icon ?? null, guesses: p.limit?.guesses ?? true, view: p.limit ? viewOf({ name: p.name, filter: p.limit.filter, editor: p.limit.editor }) : toView({ only: [], never: [] }), profile: { edits: p.edits ?? false, copy: false } }
  }
}
export const profiles = new Profiles()
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
