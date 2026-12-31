/** A quick round: a minute of picks for points. They count as any other pick; the points are only for fun. */
export const ROUND = 60_000
/** This fast, and an answer adds to the combo. */
export const FAST = 4000
export type Round = { from: number; ends: number; answers: number; combo: number; best: number; score: number; gained: number; /** The best score before this round */ high: number; done?: boolean; record?: boolean }
const TIERS = [{ at: 10, times: 4, name: 'Unstoppable' }, { at: 6, times: 3, name: 'On fire' }, { at: 3, times: 2, name: 'Hot' }]
export const tier = (combo: number) => TIERS.find(t => combo >= t.at) ?? { at: 0, times: 1, name: '' }
export const opened = (now: number, high: number): Round => ({ from: now, ends: now + ROUND, answers: 0, combo: 0, best: 0, score: 0, gained: 0, high })
/** A pick is 100, both the same 50, and up to 50 more for being fast. Fast picks in a row multiply it. Not now is nothing, and ends the row. */
export function scored(r: Round, took: number, says: 'left' | 'right' | 'tie' | 'later'): Round {
  const fast = took <= FAST, pick = says === 'left' || says === 'right', combo = fast && pick ? r.combo + 1 : 0
  const gained = says === 'later' ? 0 : ((pick ? 100 : 50) + (fast ? Math.round(50 * (1 - took / FAST)) : 0)) * tier(combo).times
  return { ...r, answers: r.answers + (says === 'later' ? 0 : 1), combo, best: Math.max(r.best, combo), score: r.score + gained, gained }
}
export const closed = (r: Round): Round => ({ ...r, done: true, record: r.score > r.high })
