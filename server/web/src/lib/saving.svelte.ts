import { again } from './answering'
import { on, Problem } from './api'
/** What every page says about changes on their way: that one takes a moment, and that one didn't work. */
const SOON = 300, SHOWN = 500, READ = 8000
// These say so themselves, or are no change of someone's: a plugin's steps, and what was watched.
const QUIET = /^\/(plugins\/[^/]+\/(api|start)|screens|me\/(plays|picks|pairs)|setup)(\/|$)/
class Saving {
  /** Changes that take longer than a moment */ slow = $state(0)
  /** What went wrong last */ wrong = $state('')
  /** Questions that wait for a server that is away */ away = $state(0)
  #gone: ReturnType<typeof setTimeout> | undefined
  /** Shows that something is being saved, once that takes a moment. Most is done before it would show. */
  async during<T>(p: Promise<T>): Promise<T> {
    let from = 0
    const t = setTimeout(() => { from = Date.now(); this.slow++ }, SOON)
    // Once there it stays long enough to be read.
    try { return await p } finally { clearTimeout(t); if (from) setTimeout(() => this.slow--, Math.max(0, SHOWN - (Date.now() - from))) }
  }
  say(what: string) { this.wrong = what; clearTimeout(this.#gone); this.#gone = setTimeout(() => (this.wrong = ''), READ) }
  close() { clearTimeout(this.#gone); this.wrong = '' }
}
export const saving = new Saving()

const failed = new WeakSet<object>()
/** Watches every change that is sent. One that fails where no page says so is said here. */
export function watch() {
  const before = on.changing, quiet = on.away
  on.away = n => { saving.away = n }
  on.changing = (answer, path) => { before(answer, path); if (QUIET.test(path)) return; saving.during(answer).catch(e => { if (e instanceof Problem) failed.add(e) }) }
  const heard = (e: PromiseRejectionEvent) => { if (e.reason instanceof Problem && failed.has(e.reason) && e.reason.status !== 401) saving.say(`That didn’t work. ${e.reason.message}`) }
  addEventListener('unhandledrejection', heard)
  return () => { on.changing = before; on.away = quiet; removeEventListener('unhandledrejection', heard) }
}

type Line = { want: unknown; saved: unknown; back: (v: unknown) => void }
const lines = new Map<string, Line>()
const rest = (ms: number) => new Promise(r => setTimeout(r, ms))
/** Saves something that already shows, such as a rating. A busy server is asked again, and of a few presses in a row the
 * last one counts, in whatever order they would have arrived. When it can't be saved, `back` gets what was. */
export function keep<T>(o: { key: string; name: string; was: T; now: T; send: (v: T) => Promise<unknown>; back: (v: T) => void }): Promise<void> {
  const l = lines.get(o.key)
  if (l) { l.want = o.now; l.back = o.back as Line['back']; return Promise.resolve() }
  const line: Line = { want: o.now, saved: o.was, back: o.back as Line['back'] }
  lines.set(o.key, line)
  return saving.during((async () => {
    try {
      for (let missed = 0; line.want !== line.saved;) {
        const v = line.want as T
        try { await o.send(v); line.saved = v; missed = 0 } catch (e) {
          if (++missed > 4 || !again(e) || (e as Problem).status === 401) { line.back(line.saved); saving.say(`${o.name} couldn’t be saved. ${(e as Error).message}`); return }
          await rest(300 * 2 ** missed)
        }
      }
    } finally { lines.delete(o.key) }
  })())
}
