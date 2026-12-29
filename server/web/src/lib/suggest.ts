/** What the page of suggestions says, from what the plugin answers. The requests are described in docs/v1/plugin-screens.md. */
import { num } from './format'

export type Counts = { open: number; later: number; added: number; rejected: number; /** They got the tag elsewhere, or can't be seen any more */ gone?: number }
export type Find = { find: number; tag?: number | null; state: string; done: number; total: number; /** Why it waits or stopped, in a word */ note: string; counts: Counts }
export type Finds = { why?: string; tag?: number | null; find?: Find | null }
export type Suggestion = { item: number; revision: number; scene: number; at: number }
export type Next = { items: Suggestion[]; after?: number | null; counts: Counts }
/** Something said on this page, to take back. `run` is the change that put the tag on. */
export type Said = { item: Suggestion; answer: string; run?: number | null }

export const looks = (f: Find | null | undefined) => !!f && !['ready', 'blocked', 'cancelled'].includes(f.state)
export const LOOKS: Record<string, string> = { rank: 'Looking through your scenes', check: 'Having the vision model check what it found' }
const WHY: Record<string, string> = {
  tag: 'Choose first which tag it stands for.', exam: 'It has to pass an exam first. That shows it is right often enough to suggest scenes.', definition: 'What it means was changed since its exam. It has to learn and pass an exam again.',
  index: 'The visual index was changed since it learned. It has to learn and pass an exam again.', model: 'The vision model is off or was changed since it learned.', changed: 'Something it goes by was changed meanwhile. Start again.',
}
/** Why it can't begin, or why it stopped. Nothing when all is well. */
export const why = (r: Finds): string => {
  if (r.why && r.why !== 'ok') return WHY[r.why] ?? 'It can’t look for scenes now.'
  return r.find?.state === 'blocked' ? (WHY[r.find.note] ?? 'It couldn’t go on.') : ''
}
/** What came of it so far, such as "12 added, 3 rejected". */
export const came = (c: Counts) => [[c.added, 'added'], [c.rejected, 'rejected'], [c.later, 'for later'], [c.gone ?? 0, 'not needed any more']].filter(([n]) => n).map(([n, w]) => `${num(n as number)} ${w}`).join(', ')
/** Those that aren't on the page yet. */
export const unseen = (got: Suggestion[], had: Iterable<number>) => { const s = new Set(had); return got.filter(i => !s.has(i.item)) }
