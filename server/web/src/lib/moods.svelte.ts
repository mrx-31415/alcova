import { all, api, type Schemas } from './api'
import { chosen, whole, type View } from './filter'
import { filterOf, morning, viewOf } from './mood'
import { forget } from './pages'
import { app } from './state.svelte'
import { store } from './tags.svelte'
/** The mood this device is in, and the one that is being made or changed. */
export type Mood = Schemas['Mood']
export type Draft = { id: number | null; name: string; icon: string | null; guesses: boolean; view: View; /** When it is the limit of a profile and no mood */ profile?: { edits: boolean; copy: boolean } }
const KEPT = 'alcova.mood', SAID = 'alcova.moodChanged'
/** What is being changed with the filter panel, and the filter of one's own that stood there. Kept for a reload. */
type Panel = { draft: Draft; own: View }

class Moods {
  list = $state.raw<Mood[]>([]); current = $state<number | null>(null)
  /** Goes up when lists have to be asked again as another mood is on. */
  turn = $state(0)
  known = $state(false)
  panel = $state<Panel | null>(null)
  /** What the editor opens with, when it isn't a mood as it is saved. */
  draft: Draft | null = null
  #timer = 0
  constructor() {
    try { this.panel = JSON.parse(sessionStorage[KEPT] ?? 'null') } catch { /* nothing was being changed */ }
    all.on = !!this.panel
    // Another tab of this browser is in the same mood.
    addEventListener('storage', e => { if (e.key === SAID) void this.load() })
    document.addEventListener('visibilitychange', () => { if (!document.hidden && this.current != null) void this.load() })
  }
  get now() { return this.list.find(m => m.id === this.current) ?? null }
  async load() {
    if (!app.me) { this.list = []; this.current = null; this.known = false; return }
    try { this.#put(await api.get<Schemas['Moods']>('/me/moods')) } catch { /* the lists work without it, and the menu asks again */ }
  }
  #put({ current, until, moods }: Schemas['Moods']) {
    const was = this.current, first = !this.known
    this.list = moods; this.current = current ?? null; this.known = true
    clearTimeout(this.#timer)
    // It is over while the page is open, such as one that is left open for the night.
    if (until) this.#timer = window.setTimeout(() => void this.load(), Math.max(1000, until * 1000 - Date.now() + 1000))
    if (!first && was !== this.current) this.#again()
  }
  /** Everything that is listed is asked again. */
  #again() { forget(); store.all = null; this.turn++ }
  async choose(id: number | null) {
    await api.put('/me/mood', id == null ? { id } : { id, until: morning() })
    this.current = id; this.#again(); localStorage[SAID] = String(Date.now())
    await this.load()
  }
  async save(d: Draft) {
    const view = whole({ ...($state.snapshot(d.view) as View), q: '' }), body = { name: d.name.trim(), icon: d.icon ?? null, guesses: d.guesses, filter: filterOf(view), editor: { sets: view.sets, cur: view.cur } }
    const m = d.id == null ? await api.post<Mood>('/me/moods', body) : await api.change<Mood>('/me/moods/' + d.id, body)
    if (m.id === this.current) { this.#again(); localStorage[SAID] = String(Date.now()) }
    await this.load()
    return m
  }
  async remove(id: number) {
    await api.delete('/me/moods/' + id)
    await this.load(); localStorage[SAID] = String(Date.now())
  }
  draftOf(m: Mood): Draft { return { id: m.id, name: m.name, icon: m.icon ?? null, guesses: m.guesses, view: viewOf(m) } }
  /** Shows the mood in the filter panel, where it can be anything. Meanwhile nothing is left out, or it couldn't be changed freely. */
  open(d: Draft) {
    this.panel = { draft: $state.snapshot(d) as Draft, own: $state.snapshot(app.scenes) as View }
    sessionStorage[KEPT] = JSON.stringify(this.panel); all.on = true; this.#again()
    app.show({ ...($state.snapshot(d.view) as View), q: '', sort: app.scenes.sort, desc: app.scenes.desc })
    if (!matchMedia('(min-width:1080px)').matches) addEventListener('hashchange', () => (app.panel = true), { once: true })
  }
  /** Back to the editor, with what is in the panel or as it was. One's own filter stands there again. */
  close(keep: boolean) {
    const p = this.panel; if (!p) return
    if (app.grouping) app.grouped(true)
    const draft = $state.snapshot(p.draft) as Draft
    if (keep) draft.view = { ...($state.snapshot(app.scenes) as View), q: '' }
    this.panel = null; sessionStorage.removeItem(KEPT); all.on = false
    app.scenes = $state.snapshot(p.own) as View; app.changed(); this.#again()
    this.draft = draft; location.hash = (draft.profile ? '#/settings/profiles/' : '#/settings/moods/') + (draft.id ?? 'new')
  }
  /** Makes one from the filter on the page. */
  from(view: View) { this.draft = { id: null, name: '', icon: null, guesses: true, view: { ...($state.snapshot(view) as View), q: '' } }; location.hash = '#/settings/moods/new' }
  /** The next person using this tab starts without them. */
  clear() { this.list = []; this.current = null; this.known = false; this.panel = null; this.draft = null; all.on = false; sessionStorage.removeItem(KEPT) }
}
export const moods = new Moods()
export const some = (v: View) => chosen(v).length > 0
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
