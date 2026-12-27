/** The rows of a tree of things that are under each other, such as tags. Something with two parents is in both places. */
type Id = number | string
export type Leaf = { id: Id; name: string; parents: Id[]; children: Id[]; category?: string | null; group?: string | null }
/** Rows are keyed by their path. `dim` is one that is only there for what is below it. */
export type Row<T> = { key: string; depth: number; open: boolean; kids: number; dim: boolean; t?: T; head?: { id: string; name: string; n: number } }
/** StashDB's groups of categories, in its order; your own categories after them. */
export const GROUPS: Record<string, string> = { PEOPLE: 'People', SCENE: 'Scene', ACTION: 'Action' }
/** From the top down, under StashDB's groups and categories if asked for and there are any. When `narrowed`, those that fit and what is above them, all open. */
export function treeOf<T extends Leaf>(m: Map<T['id'], T>, fit: Set<T['id']>, how: { narrowed: boolean; open: Id[]; bycat: boolean; order: (a: T, b: T) => number }): Row<T>[] {
  const { narrowed, order } = how, keepIds = new Set<Id>(fit), get = (i: Id) => m.get(i as T['id'])
  if (narrowed) for (const i of fit) { const todo = [...(get(i)?.parents ?? [])]; while (todo.length) { const p = todo.pop()!; if (!keepIds.has(p)) { keepIds.add(p); todo.push(...(get(p)?.parents ?? [])) } } }
  const shown = [...keepIds].map(get).filter(t => t !== undefined), rows: Row<T>[] = []
  const isOpen = (k: Id, kids: number) => kids > 0 && (narrowed || how.open.includes(k))
  const add = (t: T, depth: number, path: string, been: Set<Id>) => {
    const kids = t.children.filter(c => keepIds.has(c) && !been.has(c)).map(get).filter(t => t !== undefined).sort(order)
    const key = path + '/' + t.id, open = isOpen(t.id, kids.length)
    rows.push({ key, t, depth, open, kids: kids.length, dim: !fit.has(t.id) })
    if (open) for (const k of kids) add(k, depth + 1, key, new Set([...been, k.id]))
  }
  // Tops of a set: those with nothing above them in it; those only in a loop count as tops themselves.
  const topsOf = (set: T[]) => {
    const ids = new Set<Id>(set.map(t => t.id)), tops = set.filter(t => !t.parents.some(p => ids.has(p)))
    const reach = new Set<Id>(), walk = (i: Id) => { if (reach.has(i)) return; reach.add(i); for (const c of get(i)?.children ?? []) if (ids.has(c)) walk(c) }
    tops.forEach(t => walk(t.id))
    for (const t of set) if (!reach.has(t.id)) { tops.push(t); walk(t.id) }
    // Branches first, then those on their own.
    return tops.sort((a, b) => Number(!a.children.length) - Number(!b.children.length) || order(a, b))
  }
  const under = (l: T[], depth: number, path: string) => { for (const t of topsOf(l)) add(t, depth, path, new Set([t.id])) }
  const head = (id: string, name: string, items: T[], depth: number, path: string, inside: () => void) => {
    const open = isOpen(id, items.length)
    rows.push({ key: path + '/' + id, depth, open, kids: items.length, dim: false, head: { id, name, n: items.filter(t => fit.has(t.id)).length } })
    if (open) inside()
  }
  if (!how.bycat || !shown.some(t => t.category)) { under(shown, 0, ''); return rows }
  const groups = new Map<string, Map<string, T[]>>()
  for (const t of shown) { const g = t.category ? t.group ?? 'own' : 'none', c = t.category ?? ''; if (!groups.has(g)) groups.set(g, new Map()); const cs = groups.get(g)!; cs.set(c, [...(cs.get(c) ?? []), t]) }
  const gorder = [...Object.keys(GROUPS), ...[...groups.keys()].filter(g => !(g in GROUPS) && g !== 'own' && g !== 'none').sort(), 'own', 'none']
  for (const g of gorder.filter(g => groups.has(g))) {
    const cs = groups.get(g)!, all = [...cs.values()].flat()
    if (g === 'none') { head('g:none', 'No category', all, 0, '', () => under(all, 1, '/g:none')); continue }
    head('g:' + g, GROUPS[g] ?? (g === 'own' ? 'Your own categories' : g), all, 0, '', () => {
      for (const [c, l] of [...cs].sort((a, b) => a[0].localeCompare(b[0]))) head('c:' + c, c, l, 1, '/g:' + g, () => under(l, 2, `/g:${g}/c:${c}`))
    })
  }
  return rows
}
