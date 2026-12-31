import type { Schemas } from './api'
/** Choosing between two (docs/v1/plugin-picks.md): what waits, and what was said and still has to reach the server. */
export type Pair = Schemas['Pair']
export type Kind = Schemas['PickKind']
export type Way = Schemas['PickSays'] | 'later'
export type Job = { request: string; pair: Pair; says: Way; /** The final of a tournament between this many */ cup?: number }
/** The same two, whichever side they are on. */
export const keyOf = (p: Pair) => [p.left.id, p.right.id].sort((a, b) => a - b).join()
export const QUESTIONS: Record<Kind, string> = { performer: 'Who would you rather see more of?', studio: 'Which studio would you rather see more of?', tag: 'Which would you rather see more of?' }
/** The key for each answer, on a keyboard. On a TV the arrows move, as everywhere. */
export const KEYS: Record<string, Way | 'back'> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowDown: 'tie', s: 'later', z: 'back' }
/** What an earlier visit couldn't send. */
export function left(kept: string | null): Job[] {
  try { const l = JSON.parse(kept ?? '[]'); return Array.isArray(l) ? l.filter(j => typeof j?.request === 'string' && j.pair?.left?.id && j.pair?.right?.id && j.says) : [] } catch { return [] }
}
/** How far someone just went on the ladder. */
export type Moved = { id: number; by: number; first: boolean }
export function moves(before: number[], after: number[], ids: number[]): Moved[] {
  return ids.filter(i => after.includes(i)).map(id => { const was = before.indexOf(id); return { id, by: was < 0 ? 0 : was - after.indexOf(id), first: was < 0 } })
}
/** The rungs to show: the best one, and these with who is next to them. What is left out is counted. All of them without `ids`. */
export function around(all: number[], ids: number[] | null): (number | { more: number; after: number })[] {
  if (!ids || all.length <= 9) return all
  const near = ids.map(i => all.indexOf(i)).filter(i => i >= 0), out: (number | { more: number; after: number })[] = []
  let more = 0
  const gap = (i: number) => { if (more === 1) out.push(all[i - 1]); else if (more) out.push({ more, after: all[i - more - 1] }); more = 0 }
  all.forEach((id, i) => { if (!i || near.some(n => Math.abs(n - i) < 2) || (near.length < 1 && i < 7)) { gap(i); out.push(id) } else more++ })
  gap(all.length)
  return out
}
type Rung = Pick<Schemas['LadderRung'], 'id' | 'name' | 'won' | 'lost' | 'same'>
/** What is worth telling about a pick: a name, and what became of them. `big`: that is celebrated. */
export function tells(before: Rung[], after: Rung[], ids: number[], tie: boolean, placed: number): { name: string; text: string; big: boolean } | null {
  const was = (id: number) => before.findIndex(r => r.id === id), is = (id: number) => after.findIndex(r => r.id === id), [win, lose] = ids, at = is(win)
  if (at < 0) return null
  const name = after[at].name
  if (!tie && !at && after.length > 3 && was(win) !== 0) return { name, text: 'is your new #1', big: true }
  if (!tie && was(win) >= 0 && was(lose) >= 0 && was(win) - was(lose) >= 3) return { name, text: `came from #${was(win) + 1} and beat #${was(lose) + 1}`, big: false }
  for (const id of ids) { const r = after[is(id)]; if (r && r.won + r.lost + r.same === placed) return { name: r.name, text: `has a place now: #${is(id) + 1}`, big: false } }
  return was(win) - at >= 3 && was(win) >= 0 ? { name, text: `went up ${was(win) - at} places`, big: false } : null
}
