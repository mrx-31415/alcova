import type { Schemas } from './api'
/** Which tags the choices on their page let through. Everything is worked out from the list the server sent, which has only what this person may see. */
export type Tag = Pick<Schemas['TagCard'], 'id' | 'name' | 'aliases' | 'category' | 'scenes' | 'total' | 'moments' | 'performers' | 'parents' | 'children'>
export type Span = { from?: number; to?: number }
export type Uses = 'own' | 'below' | 'moments'
/** `under` and `above` are tags: what is anywhere below one of them, or above one. `uses` are ranges. */
export type TagChoice = { cats: string[]; only: string[]; under: number[]; above: number[]; uses: Partial<Record<Uses, Span>> }
export const none = (): TagChoice => ({ cats: [], only: [], under: [], above: [], uses: {} })
/** Scenes a tag is on itself, those that only have a tag below it, and moments: never added up. */
export const USES: Record<Uses, [string, (t: Tag) => number]> = { own: ['Scenes with the tag itself', t => t.scenes], below: ['Scenes only through tags below', t => t.total - t.scenes], moments: ['Moments', t => t.moments] }
export const ONLY: Record<string, [string, (t: Tag) => boolean]> = {
  moments: ['With moments', t => t.moments > 0],
  unused: ['Not used', t => t.total === 0 && t.moments === 0 && t.performers === 0],
  once: ['Used once', t => t.scenes === 1],
  top: ['At the top of the tree', t => !t.parents.length && t.children.length > 0],
  loose: ['Not in the tree', t => !t.parents.length && !t.children.length],
  many: ['Under several tags', t => t.parents.length > 1],
  nocat: ['Without a category', t => !t.category],
  alias: ['With other names', t => t.aliases.length > 0],
  noalias: ['Without other names', t => !t.aliases.length],
}
/** Everything reached from these by going one way through the tree. They aren't in it themselves, also not in a loop. */
export function reach(from: number[], way: 'parents' | 'children', byId: Map<number, Tag>): Set<number> {
  const out = new Set<number>(), todo = [...from]
  while (todo.length) for (const n of byId.get(todo.pop()!)?.[way] ?? []) if (!out.has(n)) { out.add(n); todo.push(n) }
  for (const f of from) out.delete(f)
  return out
}
export const open = (s?: Span) => s?.from == null && s?.to == null
/** The tags that fit everything chosen. */
export function fitting<T extends Tag>(all: T[], c: TagChoice): T[] {
  const byId = new Map(all.map(t => [t.id, t] as const)), below = reach(c.under, 'children', byId), over = reach(c.above, 'parents', byId)
  const uses = (Object.keys(USES) as Uses[]).filter(k => !open(c.uses[k]))
  return all.filter(t => c.only.every(o => ONLY[o]?.[1](t)) && (!c.cats.length || c.cats.includes(t.category ?? '')) && (!c.under.length || below.has(t.id)) && (!c.above.length || over.has(t.id))
    && uses.every(k => { const n = USES[k][1](t), { from, to } = c.uses[k]!; return (from == null || n >= from) && (to == null || n <= to) }))
}
