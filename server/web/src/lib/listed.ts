import type { Leaf } from './tag-tree'
/** What a plugin lists to choose from, when its items can stand for tags. docs/v1/plugin-screens.md describes it. */
export type Item = { id: string; name: string; tag: number | null; parents: string[]; /** Someone wants it without a tag */ alone?: boolean; /** A few words about it */ note?: string; /** What is so of it, by the fields of the list's marks */ marks?: string[]; about?: string; /** Its version */ revision?: number; /** How often each word was said */ counts?: Record<string, number>; /** It was put away */ away?: boolean; /** Those it can't be together with */ apart?: string[] }
/** What is said about one: the tag it stands for, or none, and that that is how it is meant */
export type Link = { request: string; item: string; tag: number | null; alone?: boolean }
type Tag = { id: number; name: string; aliases: string[]; parents: number[] }
const low = (s: string) => s.trim().toLowerCase()
export const itemOf = (x: Record<string, unknown>, from: { id: string; name: string; tag?: string | null; parents?: string | null; alone?: string | null; note?: string | null; marks?: { field: string }[]; about?: string | null; revision?: string | null; counts?: string | null; away?: { field: string } | null; apart?: { field: string } | null }): Item => {
  const tag = from.tag ? x[from.tag] : null, parents = from.parents ? x[from.parents] : null
  const marks = from.marks?.flatMap(m => (x[m.field] === true ? [m.field] : [])) ?? []
  return { id: String(x[from.id]), name: String(x[from.name]), tag: typeof tag === 'number' ? tag : null, parents: Array.isArray(parents) ? parents.map(String) : [], ...(from.alone && x[from.alone] === true ? { alone: true } : {}), ...(from.note && x[from.note] ? { note: String(x[from.note]) } : {}), ...(marks.length ? { marks } : {}),
    ...(from.about ? { about: String(x[from.about] ?? '') } : {}), ...(from.revision ? { revision: Number(x[from.revision] ?? 0) } : {}), ...(from.counts && x[from.counts] ? { counts: x[from.counts] as Record<string, number> } : {}), ...(from.away && x[from.away.field] === true ? { away: true } : {}), ...(from.apart ? { apart: ((x[from.apart.field] as unknown[]) ?? []).map(String) } : {}) }
}
/** The items of the nearest tags above a tag: tags without an item are passed through. */
export function nearest(tag: number, tags: Map<number, Tag>, items: Map<number, Item>): string[] {
  const out = new Set<string>(), been = new Set([tag]), todo = [...(tags.get(tag)?.parents ?? [])]
  while (todo.length) {
    const p = todo.pop()!
    if (been.has(p)) continue
    been.add(p)
    const i = items.get(p)
    if (i) out.add(i.id); else todo.push(...(tags.get(p)?.parents ?? []))
  }
  return [...out]
}
/** Those that stand for a tag go by the name the tag has now. */
export const named = (items: Item[], tags: Map<number, Tag>): Item[] => items.map(i => { const t = i.tag == null ? undefined : tags.get(i.tag); return t ? { ...i, name: t.name } : i })
export const byTag = (items: Item[]) => new Map(items.flatMap(i => (i.tag == null ? [] : [[i.tag, i] as const])))
/** The items as a tree: under what the plugin says, and under the items of the tags above theirs. */
export function leaves(items: Item[], tags: Map<number, Tag>): Map<string, Leaf & { id: string; item: Item }> {
  const linked = byTag(items), there = new Set(items.map(i => i.id))
  const all = new Map(items.map(i => [i.id, { id: i.id, name: i.name, item: i, children: [] as string[], parents: [...new Set([...i.parents, ...(i.tag == null ? [] : nearest(i.tag, tags, linked))])].filter(p => there.has(p) && p !== i.id) }]))
  for (const l of all.values()) for (const p of l.parents) all.get(p)!.children.push(l.id)
  return all
}
/** An item that may be this tag, though nobody said so: the same name first, else one of the tag's other names. */
export function maybe(tag: Tag, items: Item[]): { item: Item; exact: boolean } | undefined {
  const free = items.filter(i => i.tag == null), exact = free.find(i => low(i.name) === low(tag.name))
  if (exact) return { item: exact, exact: true }
  const item = free.find(i => tag.aliases.some(a => low(a) === low(i.name)))
  return item && { item, exact: false }
}
/** Items and tags with the same name that aren't linked. A name that two tags have says nothing. */
export function pairs<T extends Tag>(items: Item[], tags: T[]): { item: Item; tag: T }[] {
  const linked = byTag(items), named = new Map<string, T | null>()
  for (const t of tags) named.set(low(t.name), named.has(low(t.name)) ? null : t)
  return items.flatMap(item => { const tag = item.tag == null ? named.get(low(item.name)) : null; return tag && !linked.has(tag.id) ? [{ item, tag }] : [] })
}
/** Where a tag is, from the top down, along the first parent. */
export function pathOf(id: number, tags: Map<number, Tag>): string {
  const out: string[] = [], been = new Set([id])
  let t = tags.get(id)
  while (t?.parents.length) { const p = Math.min(...t.parents); if (been.has(p)) break; been.add(p); t = tags.get(p); if (t) out.unshift(t.name) }
  return out.join(' › ')
}
/** What an item could be kept apart from: not what is above or below it, and first those beside it, which are the likeliest to be taken for it. */
export function besides(id: string, items: Item[], tags: Map<number, Tag>): { near: Item[]; other: Item[] } {
  const all = leaves(items, tags), up = (i: string, been = new Set<string>()): Set<string> => { for (const p of (all.get(i)?.parents ?? []).map(String)) if (!been.has(p)) { been.add(p); up(p, been) } return been }
  const above = up(id), beside = new Set(all.get(id)?.parents.map(String)), out = { near: [] as Item[], other: [] as Item[] }
  for (const l of [...all.values()].sort((a, b) => a.name.localeCompare(b.name))) if (l.id !== id && !above.has(l.id) && !up(l.id).has(id)) out[l.parents.some(p => beside.has(String(p))) ? 'near' : 'other'].push(l.item)
  return out
}
