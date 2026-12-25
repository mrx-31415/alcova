import { day, num } from './format'
export type Place = { name: string; first: number }
const NONE: Record<string, string> = { 'my.last_played': 'Not watched', 'my.rating': 'Not rated', duration: 'Length not known' }
/** What a part of a list is called, by what it is sorted by. */
export function called(name: string, sort: string): string {
  if (!name) return NONE[sort] ?? 'No date'
  if (sort === 'my.rating') return `Rated ${num(+name / 20)}`
  if (sort === 'duration') return `${+name / 60}–${+name / 60 + 10} minutes`
  return sort === 'title' ? name : day(name)
}
/** The part that number `i` of the list is in. */
export function within(l: Place[], i: number): Place | undefined {
  let a = 0, b = l.length
  while (a < b) { const m = (a + b) >> 1; if (l[m].first <= i) a = m + 1; else b = m }
  return l[a - 1]
}
/** The parts to write along a line of this height: whole years in place of months, and none closer than there is room for. */
export function marks(l: Place[], total: number, height: number, sort: string, room = 22): { text: string; at: number }[] {
  const out: { text: string; at: number }[] = []
  let was: string | undefined
  for (const p of l) {
    const text = !p.name ? '–' : /^\d{4}(-\d\d)?$/.test(p.name) && sort !== 'duration' ? p.name.slice(0, 4) : sort === 'my.rating' ? num(+p.name / 20) : sort === 'duration' ? `${+p.name / 60}′` : p.name
    if (text === was) continue
    was = text
    const at = p.first / Math.max(1, total)
    if (!out.length || (at - out.at(-1)!.at) * height >= room) out.push({ text, at })
  }
  return out
}
/** A list begins at a whole row, so that rows stay as they are when what is before gets added. */
export const row = (i: number, columns: number) => Math.floor(Math.max(0, i) / columns) * columns
