import { api, type Schemas } from './api'
type Card = Schemas['Card']
type Shown = {
  /** New scenes, as if one of one's own had just come in */ matching: { all: Schemas['NewScenes']; pick: number; own: boolean; pictures: Record<number, string> } | null
  /** Duplicates, as if there was a smaller copy of one */ duplicates: { at: 'same' | 'alike' | 'other_length' | 'extra' | 'trash'; got: Schemas['Duplicates']; said: string; extra: Schemas['Extra']; /** Only for administrators */ trash: Schemas['Trash'] | null; emptying: boolean } | null
  /** The moments of a scene, with some that aren't there */ moments: Schemas['Moment'][] | null
  /** The window that adds a moment is open, at this time and with this tag */ adding: { at: number; tag: number | null } | null
}
/** What help shows on a page in place of what is there. It is only ever shown: while help is open, nothing is sent that changes anything. */
export const demo = $state<Shown>({ matching: null, duplicates: null, moments: null, adding: null })
export const clear = () => { demo.matching = demo.duplicates = demo.moments = demo.adding = null }
export const EXAMPLE = -9
const named = (c: Card, lines = c.height) => [c.studio?.name, c.title, lines && `${lines}p`].filter(Boolean).join('.').replace(/[^\p{L}\p{N}.]+/gu, '.') + '.mp4'
const page = (limit: number) => api.post<Schemas['Page']>('/scenes/query', { filter: null, sort: 'created_at', desc: true, limit }).then(p => p.items)

/** Two scenes for the example: one that is well known, and another it could be mixed up with, best of the same studio or with the same performer. */
export function pair(all: Card[]): [Card, Card] | null {
  const good = all.filter(c => c.cover && c.duration && c.studio && c.performers.length), far = (a: Card, b: Card) => Math.abs(a.duration! - b.duration!) >= 60
  const near = (a: Card, b: Card) => (a.studio!.id === b.studio!.id ? 1 : 0) + (a.performers.some(p => b.performers.some(x => x.id === p.id)) ? 2 : 0)
  let best: [Card, Card] | null = null, most = -1
  for (const a of good) for (const b of good) if (a !== b && far(a, b) && near(a, b) > most) { best = [a, b]; most = near(a, b) }
  return best
}
export type Matching = { it: Card; off: number; show(o: { wrong?: boolean; own?: boolean; known?: boolean; done?: boolean }): void }
/** Nothing in a library where no scene has its details yet. */
export async function matching(): Promise<Matching | null> {
  const two = await page(60).then(pair, () => null)
  if (!two) return null
  const [it, other] = two
  const match = (c: Card, id: number, why: string, known: boolean): Schemas['Candidate'] => ({
    id, title: c.title, studio: c.studio?.name, date: c.date, duration: c.duration, has_picture: true, service: 'StashDB', sure: false, why, pictures: [], new_tags: [], other_tags: 0, tags: [], more: {} as Schemas['More'],
    performers: c.performers.map((p, i) => ({ id: String(p.id), name: p.name, state: i || known ? 'here' : 'unclear', here: [p] }) as unknown as Schemas['Somebody']),
  })
  return { it, off: Math.abs(it.duration! - other.duration!), show({ wrong = false, own = false, known = false, done = false }) {
    demo.matching = { pick: wrong ? 0 : 1, own, pictures: { [EXAMPLE]: other.cover!, [EXAMPLE - 1]: it.cover! }, all: {
      more: 0, services: true, new_files: 'ask', last: done ? { at: 0, run: 0, scenes: 1, performers: [] } : null,
      scenes: [{ askable: true, file: named(it), scene: it, services: [], state: done ? 'done' : 'choice', run: done ? 0 : null, matches: [match(other, EXAMPLE, 'the name is alike', true), match(it, EXAMPLE - 1, 'the name and the length fit', known)] }],
    } }
  } }
}

/** How far the example is: two scenes, one with a file too many, or that file is in the trash. */
type Far = 'two' | 'one' | 'trash'
export type Twice = { it: Card; /** Whether whoever looks may use the trash, and whether it is turned on */ trash: 'on' | 'off' | null; show(far?: Far, at?: 'alike' | 'extra' | 'trash', o?: { said?: boolean; emptying?: boolean }): void }
export async function duplicates(administrator: boolean): Promise<Twice | null> {
  try {
    const it = (await page(60)).find(c => c.cover && !c.missing && (c.height ?? 0) >= 720)
    const f = it && (await api.get<Schemas['Scene']>('/scenes/' + it.id)).file
    if (!it || !f) return null
    const lines = f.height! > 1080 ? 1080 : f.height! > 720 ? 720 : 480, small = lines / f.height!, name = f.path.split('/').at(-1)!, size = Math.round(f.size * small * small)
    const file = (id: number, more: Partial<Schemas['DuplicateFile']>): Schemas['DuplicateFile'] => ({ id, name, folder: '', library: '', plays: true, same: id, size: f.size, height: f.height, width: f.width, duration: it.duration, video_codec: f.video_codec, audio_codec: f.audio_codec, bit_rate: f.bit_rate, ...more })
    const keep = file(EXAMPLE, { library: 'Videos' }), copy = file(EXAMPLE - 1, { library: 'Videos', folder: 'Downloads', name: named(it, lines), size, height: lines, width: Math.round((f.width ?? 0) * small), bit_rate: f.bit_rate && Math.round(f.bit_rate * small * small), apart: 2 })
    const group: Schemas['Group'] = { against: keep.id, keep: keep.id, into: it.id, extra: size, needs: 2, why: ['resolution', 'filled'], scenes: [{ scene: it, files: [keep] }, { scene: { ...it, id: EXAMPLE, title: copy.name, studio: null, date: null, performers: [] }, files: [copy] }] }
    // Whoever may use the trash sees how, even if it isn't turned on yet.
    const bin = administrator ? await api.get<Schemas['Trash']>('/trash').catch(() => null) : null
    const spare: Schemas['ExtraFile'] = { file: copy, keep: name, scene: it.id, title: it.title }, gone: Schemas['InTrash'] = { at: Math.floor(Date.now() / 1000), id: copy.id, name: copy.name, path: `Videos/Downloads/${copy.name}`, scene: it.id, size, title: it.title, last: false }
    return { it, trash: bin && (bin.on ? 'on' : 'off'), show(far = 'two', at = 'alike', { said = false, emptying = false } = {}) {
      const two = far === 'two', binned = far === 'trash'
      demo.duplicates = {
        at, emptying, said: !said ? '' : binned ? '1 file moved to the trash' : `2 scenes are one now: ${it.title}`,
        got: { same: 0, alike: two ? 1 : 0, other_length: 0, left: 0, unknown: 0, groups: two && at === 'alike' ? [group] : [] },
        extra: far === 'one' ? { size, files: [spare] } : { size: 0, files: [] }, trash: bin && { on: true, size: binned ? size : 0, files: binned ? [gone] : [] },
      }
    } }
  } catch { return null }
}

/** The moments that are there, or two that aren't if there are none, and one more that is added. */
export function moments(there: Schemas['Moment'][], length: number, name = 'Your moment') {
  const at = (id: number, share: number, title: string): Schemas['Moment'] => ({ id, seconds: Math.round(length * share), title })
  const added = (seconds: number) => ({ id: EXAMPLE, seconds, title: name })
  const some = there.length ? there : [at(EXAMPLE - 1, .2, 'Beginning'), at(EXAMPLE - 2, .7, 'The best part')]
  return { some, more: (seconds: number) => [...some, added(seconds)].toSorted((a, b) => a.seconds - b.seconds) }
}
