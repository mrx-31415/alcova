import { api, type Schemas } from './api'
import { seed } from './pages'
/** What was answered in one scene, to take it back. */
export type Did = { scene: number; run: number | null; refuse: number[]; refuse_tags: string[]; moments: number; tags: number }
type Walk = { /** The scenes to go through, in order */ ids: number[]; /** One entry under Changes for all of them */ run: number | null; did: Did[] }

/** The next scene without an answer after this one, or the first one left for later. */
export function after(w: Pick<Walk, 'ids' | 'did'>, scene: number, round = false): number | null {
  const done = new Set(w.did.map(d => d.scene)), open = (i: number) => i !== scene && !done.has(i)
  return w.ids.slice(w.ids.indexOf(scene) + 1).find(open) ?? (round ? w.ids.find(open) ?? null : null)
}
export const left = (w: Pick<Walk, 'ids' | 'did'>) => { const done = new Set(w.did.map(d => d.scene)); return w.ids.filter(i => !done.has(i)).length }
export const sum = (did: Did[]) => did.reduce((n, d) => ({ moments: n.moments + d.moments, tags: n.tags + d.tags }), { moments: 0, tags: 0 })
/** Such as "3 moments and 1 tag". */
export function counted(moments: number, tags: number) {
  const of = (n: number, one: string) => (n ? `${n.toLocaleString('en')} ${one}${n === 1 ? '' : 's'}` : '')
  return [of(moments, 'moment'), of(tags, 'tag')].filter(Boolean).join(' and ')
}

const KEY = 'walk'
const was = (): Walk | null => { try { return JSON.parse(sessionStorage[KEY] ?? 'null') } catch { return null } }
/** Going through the scenes where something a plugin found waits. It outlives a reload, not the window. */
export const walk = $state<{ now: Walk | null }>({ now: was() })
function keep() { try { if (walk.now) sessionStorage[KEY] = JSON.stringify(walk.now); else delete sessionStorage[KEY] } catch { /* it lasts until a reload then */ } }
export function begin(ids: number[]) { walk.now = { ids, run: null, did: [] }; keep() }
export function finish() { walk.now = null; keep() }
export function answered(d: Did) { const w = walk.now; if (!w) return
  // Passing a scene again where nothing waits any more doesn't forget what was answered there.
  if (!d.run && !d.refuse.length && !d.refuse_tags.length && w.did.some(x => x.scene === d.scene)) return
  w.did = [...w.did.filter(x => x.scene !== d.scene), d]; w.run = d.run ?? w.run; keep() }
let taken: Did | null = null
/** The answer that was just taken back in this scene, said once. */
export function takenBack(scene: number): Did | null { const d = taken; taken = null; return d?.scene === scene ? d : null }
/** Takes an answer back, the last one or that in a scene, and says in which scene that was. */
export async function back(scene?: number): Promise<number | null> {
  const d = scene == null ? walk.now?.did.at(-1) : walk.now?.did.find(x => x.scene === scene); if (!d) return null
  if (d.run && d.moments + d.tags) await api.post(`/runs/${d.run}/undo`, { scenes: [d.scene], changed: true })
  if (d.refuse.length + d.refuse_tags.length) await api.post(`/scenes/${d.scene}/found`, { reopen: d.refuse, reopen_tags: d.refuse_tags })
  walk.now!.did = walk.now!.did.filter(x => x.scene !== d.scene); keep(); taken = d
  return d.scene
}

/** The run whose end was seen already, on this device: when it last found something. */
export const seen = () => Number(localStorage.foundSeen ?? 0)
export const saw = (at: number | null | undefined) => { try { if (at) localStorage.foundSeen = Math.max(seen(), at) } catch { /* it is said again next time */ } }

// The next scene is fetched while this one is looked at, so going on doesn't wait.
let ready: { id: number; scene: Promise<Schemas['Scene']> } | null = null
export async function prepare(id: number, going: () => boolean) {
  if (ready?.id === id) return
  const scene = api.get<Schemas['Scene']>('/scenes/' + id); ready = { id, scene }; scene.catch(() => { if (ready?.id === id) ready = null })
  try {
    const s = await scene; if (s.sprites) new Image().src = s.sprites
    if (!s.file || s.missing) return
    const f = await api.get<Schemas['FoundMoments']>(`/scenes/${id}/found`)
    for (const m of f.moments.slice(0, 4)) { if (!going()) return; await (await fetch(shot(id, m))).blob() }
  } catch { /* the page asks for it itself then */ }
}
/** The exact frame that stands for a moment: a little into it. */
export const shot = (scene: number, m: { seconds: number; end?: number | null }) => `/api/v1/scenes/${scene}/frame?at=${Math.round((m.seconds + Math.min(2, ((m.end ?? m.seconds) - m.seconds) / 4)) * 10) / 10}&exact=true`
/** Goes to a scene of these, without a step in the browser's history for each. */
export function visit(id: number) {
  if (ready?.id === id) seed('/scenes/' + id, ready.scene)
  location.replace(`#/scene/${id}/found`)
}
