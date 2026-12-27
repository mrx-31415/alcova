import type { Item } from './listed'
import type { Says } from './answering'
/** What someone answered before about one picture. docs/v1/plugin-screens.md describes where it comes from. */
export type Rating = { scene: number; at: number; says: Says; revision: number }
export const idOf = (r: { scene: number; at: number }) => `${r.scene} ${r.at}`
/** Those that aren't in the list yet. A list that changed while someone looked can give one twice. */
export function joined(had: Rating[], got: Rating[]): Rating[] {
  const ids = new Set(had.map(idOf))
  return [...had, ...got.filter(r => !ids.has(idOf(r)) && ids.add(idOf(r)))]
}
/** What is sent to change one: other answers, or some taken away. The version is the one that was looked at. */
export const changing = (more: Record<string, string>, r: Rating, says: Says, clear: string[], request: string) =>
  ({ ...more, request, scene: r.scene, at: r.at, revision: r.revision, says, ...(clear.length ? { clear } : {}) })
/** How it is after that, as the plugin says or else as was asked. */
export function after(r: Rating, says: Says, clear: string[], told?: { says?: Says; revision?: number }): Rating {
  const mine = Object.fromEntries(Object.entries({ ...r.says, ...says }).filter(([k]) => !clear.includes(k)))
  return { ...r, says: told?.says ?? mine, revision: told?.revision ?? r.revision + 1 }
}
/** What was said yes to, in words. */
export const shows = (r: Rating, name: (id: string) => string) => Object.entries(r.says).filter(([, v]) => v === 'yes').map(([k]) => name(k)).join(', ')
/** The list by how often a word was said, the fewest first, and by name where that is the same. */
export const fewest = (all: Item[], word: string) => [...all].sort((a, b) => (a.counts?.[word] ?? 0) - (b.counts?.[word] ?? 0) || a.name.localeCompare(b.name))
/** The words there are numbers for, as the plugin gives them. */
export const wordsOf = (all: Item[]) => [...new Set(all.flatMap(i => Object.keys(i.counts ?? {})))]
/** What a change of one thing in a list is sent with. */
export const versioned = (from: { id: string; revision?: string | null }, i: Item, request: string) => ({ request, [from.id]: i.id, ...(from.revision && i.revision != null ? { [from.revision]: i.revision } : {}) })
export const pair = (from: { revision?: string | null }, one: Item, into: Item) => ({ from: one.id, into: into.id, ...(from.revision ? { fromRevision: one.revision ?? 0, intoRevision: into.revision ?? 0 } : {}) })
