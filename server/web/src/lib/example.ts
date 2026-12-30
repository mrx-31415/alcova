import { api, type Schemas } from './api'
import { blank, none, question, type Chip, type Choice, type View } from './filter'
type Item = { kind: Chip['kind']; id: number | string; name: string; count: number }
/** Three things of one's own library that show how choices go together: some of the first have the second, and others the third. */
export type Example = { a: Item; b: Item; c: Item; /** How many have the first, and how many both */ one: number; two: number }
/** The one nearest to this share of them. All or none of them would show nothing. */
export const nearest = (items: Item[], of: number, share: number) => items.filter(i => i.count > 0 && i.count < of).reduce<Item | undefined>((best, i) => (!best || Math.abs(i.count / of - share) < Math.abs(best.count / of - share) ? i : best), undefined)
const chip = (i: Item): Chip => ({ kind: i.kind, id: i.id, name: i.name, not: false })
const set = (chips: Item[], more: Partial<Choice> = {}): Choice => ({ ...none(), chips: chips.map(chip), ...more })
const view = (sort: string, ...sets: Choice[]): View => ({ ...blank(sort), sets })
export const steps = (e: Example, sort: string) => ({
  one: view(sort, set([e.a])), two: view(sort, set([e.a, e.b])),
  group: view(sort, set([e.a], { groups: [{ ...set([e.b, e.c]), id: 1, mode: 'any' }] })),
  or: view(sort, set([e.a, e.b]), set([e.c])),
})
/** Nothing if the library is too small for one, or it can't be asked. */
export async function example(page: 'scenes' | 'moments'): Promise<Example | null> {
  const kinds = ['tags', 'performers', 'studio'] as const
  const lists = async (v: View) => {
    const { filter, q } = question(v), got = await api.post<Schemas['FilterList'][]>(`/${page}/filter-lists`, { filter, q, lists: kinds.map(list => ({ list, limit: 40 })) })
    return got.map((l, i) => l.items.map(x => ({ ...x, kind: kinds[i] }) as Item))
  }
  try {
    const [all, [tags]] = await Promise.all([api.post<{ total: number }>(`/${page}/query`, { ...question(blank()), limit: 0 }).then(r => r.total), lists(blank())])
    const a = nearest(tags, all, .4); if (!a) return null
    const [near, who, from] = (await lists(view('date', set([a])))).map(l => l.filter(i => i.kind !== 'tags' || i.id !== a.id))
    const b = nearest(near, a.count, .5) ?? nearest(who, a.count, .5); if (!b) return null
    const left = [near, who, from].map(l => l.filter(i => i.kind !== b.kind || i.id !== b.id)), c = nearest(left[0], a.count, .3) ?? nearest(left[1], a.count, .3) ?? nearest(left[2], a.count, .3)
    return c ? { a, b, c, one: a.count, two: b.count } : null
  } catch { return null }
}
