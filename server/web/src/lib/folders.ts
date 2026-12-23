/** Folders as the filter shows them. One name can be used in many places, such as "new", and those also say where they are: the folder they are in, or the whole way there if that is not enough. */
export type Folder = { id: string; name: string; within: string; count: number }
export function named(all: Folder[]): { id: string; name: string; count: number }[] {
  const many = (f: (x: Folder) => string) => { const n = new Map<string, number>(); for (const x of all) n.set(f(x), (n.get(f(x)) ?? 0) + 1); return (x: Folder) => n.get(f(x))! > 1 }
  const near = (x: Folder) => (x.within ? `${x.name} in ${x.within.split('/').at(-1)}` : x.name), same = many(x => x.name.toLowerCase()), still = many(x => near(x).toLowerCase())
  return all.map(x => ({ id: x.id, count: x.count, name: !same(x) ? x.name : still(x) && x.within ? `${x.name} in ${x.within}` : near(x) }))
}
