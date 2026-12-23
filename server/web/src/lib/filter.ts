/** What is chosen in the filter panel, and the question to the server it becomes. */
export type Kind = 'tags' | 'performers' | 'studio' | 'missing' | 'm.has' | 'w.type' | 'w.breasts' | 'w.butt' | 'w.shape' | 'w.hair'
export type Chip = { kind: Kind; id: number | string; name: string; not: boolean }
export type RangeKey = 'min' | 'year' | 'stars' | 'wage' | 'wcm' | 'wcup' | 'whips' | 'mlen' | 'mat'
/** A condition on any field, with the text its chip shows. */
/** `invert` is part of what the condition says, such as a cover being there; `not` is turning the chip around. */
export type Cond = { field: string; op: string; value?: unknown; text: string; invert?: boolean; not?: boolean }
export type Choice = { saved?: { name: string; filter: Node }; conds?: Cond[]; chips: Chip[]; any: Partial<Record<Kind, boolean>>; r: Partial<Record<RangeKey, [string, string]>>; height: number; unplayed: boolean; fav: boolean
  /** Groups inside this one. A group is chosen from the same things as a whole set. */ groups?: Choice[]
  /** For a group: any one of its parts is enough, and whether it is turned around. A set itself always needs all of them. */ mode?: 'any'; not?: boolean
  id?: number; /** Shown as one line in the panel */ folded?: boolean }
/** A result has to fit one of the sets completely. */
export type View = { q: string; sort: string; desc?: boolean; sets: Choice[]; cur: number; seed: number; /** The group that is being changed, by its id; else the set itself */ at?: number }
/** One thing that is chosen. Two can have the same text, such as a tag and a performer, so each has a key. */
export type Part = { key: string; text: string; not: boolean; flip?: () => void; drop: () => void; /** It is a whole group, with a place of its own in the panel */ group?: boolean }

export const none = (): Choice => ({ chips: [], any: {}, r: {}, height: 0, unplayed: false, fav: false })
export const blank = (sort = 'date'): View => ({ q: '', sort, sets: [none()], cur: 0, seed: 7 })
export const RANGES: Record<RangeKey, [string, string]> = { mlen: ['Moment length', ' s'], mat: ['Moment starts at', ' min'], min: ['Length', ' min'], year: ['Year', ''], stars: ['My rating', '/10'], wage: ['Performer’s age', ''], wcm: ['Performer’s height', ' cm'], wcup: ['Performer’s cup', ''], whips: ['Performer’s hips', '″'] }
/** A range as text; an empty end is open. */
export const span = (name: string, unit: string, a: string | number, b: string | number) => (a !== '' && b !== '' ? `${name} ${a} to ${b}${unit}` : a !== '' ? `${name} ${a}${unit} or more` : `${name} up to ${b}${unit}`)
/** Steps as the server counts them. Sizes that hold the same share one. */
export const CUPS = ['AA', 'A', 'B', 'C', 'D', 'DD / E', 'DDD / F', 'G', 'H', 'I', 'J', 'K', 'L', 'M']
/** What a moment has of its own. */
export const MOMENT_HAS: Chip[] = [['end', 'An end'], ['title', 'A title']].map(([id, name]) => ({ kind: 'm.has', id, name, not: false }))
export const LACKS: Chip[] = [['studio', 'Studio'], ['performers', 'Performers'], ['tags', 'Tags'], ['date', 'Date'], ['production_date', 'Production date'], ['director', 'Director'], ['code', 'Code'], ['file', 'File']].map(([id, name]) => ({ kind: 'missing', id, name, not: false }))

// A scene has one studio and a person one hair colour, so several of those always mean any of them.
export const alwaysAny = (kind: Kind) => kind === 'studio' || kind === 'missing' || kind.startsWith('w.')
export const isAny = (s: Choice, kind: Kind) => alwaysAny(kind) || !!s.any[kind]
export const within = (s: Choice, kind: Kind) => s.chips.filter(c => c.kind === kind && !c.not)
const without = (s: Choice, kind: Kind) => s.chips.filter(c => c.kind === kind && c.not)

/** Everything chosen in a set, as text with a way to take it away. */
export function parts(s: Choice): Part[] {
  const out: Part[] = s.chips.map(c => ({
    key: c.kind + ':' + c.id,
    text: (c.kind.startsWith('w.') ? 'Performer: ' : c.kind === 'missing' ? 'Missing: ' : c.kind === 'm.has' ? 'Moment with ' + c.name.toLowerCase() : '') + (c.kind === 'm.has' ? '' : c.name), not: c.not,
    flip: () => { c.not = !c.not }, drop: () => { s.chips = s.chips.filter(x => x !== c) },
  }))
  if (s.saved) out.unshift({ key: 'saved', text: s.saved.name, not: false, drop: () => { delete s.saved } })
  for (const k of Object.keys(RANGES) as RangeKey[]) {
    const [name, unit] = RANGES[k], [a, b] = (s.r[k] ?? ['', '']).map(v => (v !== '' && k === 'wcup' ? CUPS[+v] : v))
    if (a || b) out.push({ key: k, text: span(name, unit, a, b), not: false, drop: () => { delete s.r[k] } })
  }
  if (s.height) out.push({ key: 'height', text: s.height >= 2000 ? '4K' : `${s.height}p or better`, not: false, drop: () => { s.height = 0 } })
  if (s.unplayed) out.push({ key: 'unplayed', text: 'Not watched yet', not: false, drop: () => { s.unplayed = false } })
  if (s.fav) out.push({ key: 'fav', text: 'Favourites', not: false, drop: () => { s.fav = false } })
  for (const [i, c] of (s.conds ?? []).entries()) out.push({ key: 'cond:' + i, text: c.text, not: !!c.not, flip: () => { c.not = !c.not }, drop: () => { s.conds = s.conds!.filter(x => x !== c) } })
  for (const g of s.groups ?? []) if (filled(g)) out.push({ key: 'group:' + g.id, text: say(g), not: !!g.not, group: true, flip: () => { g.not = !g.not }, drop: () => { s.groups = s.groups!.filter(x => x !== g) } })
  return out
}
/** Whether anything is chosen in it. An empty group asks for nothing, so it is left out. */
export const filled = (s: Choice): boolean => parts(s).length > 0
/** What is chosen in a group, in words, without saying whether it is turned around. */
export function say(s: Choice): string {
  const all = parts(s).map(p => (p.not ? 'not ' : '') + p.text)
  return all.length === 1 ? all[0] : `(${all.join(s.mode === 'any' ? ' or ' : ' and ')})`
}
/** Every group in it, also those inside others, with how deep each is. */
export const groups = (s: Choice, depth = 1): [Choice, number][] => (s.groups ?? []).flatMap(g => [[g, depth] as [Choice, number], ...groups(g, depth + 1)])
/** Groups inside groups: enough for anyone, and well within what the server takes. */
export const DEEPEST = 5
/** What the panel's choices go into: the group being changed, or the set. */
export const target = (v: View): Choice => (v.at != null ? groups(v.sets[v.cur]).find(([g]) => g.id === v.at)?.[0] : undefined) ?? v.sets[v.cur]
/** Puts an empty group in what is being changed, and goes on in it. Two parts of a set both have to fit, so a group starts with any. */
export function addGroup(v: View) {
  const all = v.sets.flatMap(s => groups(s)), id = 1 + Math.max(0, ...all.map(([g]) => g.id!)), into = target(v)
  into.groups = [...(into.groups ?? []), { ...none(), id, mode: 'any' }]; v.at = id
}
export function dropGroup(v: View, id: number) {
  const without = (s: Choice) => { if (s.groups) { s.groups = s.groups.filter(g => g.id !== id); s.groups.forEach(without) } }
  v.sets.forEach(without)
  if (v.at != null && !groups(v.sets[v.cur]).some(([g]) => g.id === v.at)) v.at = undefined
}
/** Ends changing a group: those left empty go. */
export function closeGroup(v: View) {
  const without = (s: Choice) => { if (s.groups) { s.groups.forEach(without); s.groups = s.groups.filter(filled) } }
  v.sets.forEach(without); v.at = undefined
}

export type Node = Record<string, unknown>
/** A set or group as a condition. `skip` leaves out what is chosen of one kind, and `but` a group, for counting what else could be. */
export function node(s: Choice, skip?: Kind, but?: Choice): Node {
  // What belongs together, such as the two ends of a range, stays together when any one part is enough.
  const units: Node[][] = [], add = (...n: (Node | false | 0 | '')[]) => { const some = n.filter(Boolean) as Node[]; if (some.length) units.push(some) }
  const is = (field: string, op: string, value: unknown): Node => ({ field, op, value })
  if (s.saved) add(s.saved.filter)
  const ids = (field: Kind, value: unknown[]) => ({ field, op: 'any', value, children: field !== 'performers' })
  for (const kind of ['tags', 'performers', 'studio'] as const) {
    const a = within(s, kind).map(c => c.id)
    if (a.length && kind !== skip) isAny(s, kind) ? add(ids(kind, a)) : a.forEach(i => add(ids(kind, [i])))
    without(s, kind).forEach(c => add({ not: ids(kind, [c.id]) }))
  }
  const r = (k: RangeKey) => s.r[k] ?? ['', '']
  const [m1, m2] = r('min'), [y1, y2] = r('year'), [s1, s2] = r('stars')
  add(m1 && is('duration', 'gte', +m1 * 60), m2 && is('duration', 'lt', +m2 * 60 + 60))
  add(y1 && is('date', 'gte', y1), y2 && is('date', 'lt', String(+y2 + 1)))
  add(s1 && is('my.rating', 'gte', +s1 * 10), s2 && is('my.rating', 'lt', +s2 * 10 + 10))
  // A moment's own. Their length is in seconds, where they start in minutes.
  const [l1, l2] = r('mlen'), [a1, a2] = r('mat')
  add(l1 && is('moment.length', 'gte', +l1), l2 && is('moment.length', 'lte', +l2))
  add(a1 && is('moment.seconds', 'gte', +a1 * 60), a2 && is('moment.seconds', 'lt', +a2 * 60 + 60))
  const own = (c: Chip) => ({ field: c.id === 'end' ? 'moment.length' : 'moment.title', op: 'is_null' })
  s.chips.filter(c => c.kind === 'm.has').forEach(c => add(c.not ? own(c) : { not: own(c) }))
  if (s.height) add(is('height', 'gte', s.height))
  if (s.unplayed) add(is('my.plays', 'eq', 0))
  if (s.fav) add(is('my.favorite', 'eq', true))
  const lack = (c: Chip) => ({ field: c.id, op: 'is_null' })
  if (within(s, 'missing').length) add({ any: within(s, 'missing').map(lack) })
  without(s, 'missing').forEach(c => add({ not: lack(c) }))
  // One and the same performer has to fit all of this.
  const w: Record<string, unknown> = {}
  for (const not of [false, true]) {
    const some: Record<string, unknown[]> = {}
    for (const c of s.chips) if (c.kind.startsWith('w.') && c.not === not) (some[c.kind.slice(2)] ??= []).push(c.id)
    if (Object.keys(some).length) w[not ? 'out' : 'in'] = some
  }
  for (const [k, name] of [['wage', 'age'], ['wcm', 'cm'], ['wcup', 'cup'], ['whips', 'hips']] as const) if (r(k).some(v => v !== '')) w[name] = r(k).map(v => (v === '' ? null : +v))
  if (Object.keys(w).length) add({ performer: w })
  for (const c of s.conds ?? []) { const one = { field: c.field, op: c.op, ...('value' in c ? { value: c.value } : {}) }; add(!c.invert !== !c.not ? { not: one } : one) }
  for (const g of s.groups ?? []) if (g !== but && filled(g)) add(node(g))
  const whole = s.mode === 'any' ? { any: units.map(u => (u.length > 1 ? { all: u } : u[0])) } : { all: units.flat() }
  return s.not ? { not: whole } : whole
}
/** What the counts beside the choices are of: the rest of the set and, where all parts have to fit, what the group being changed has so far. */
export function around(v: View, skip?: Kind): Node {
  const set = v.sets[v.cur], g = target(v)
  if (g === set) return node(set, skip)
  const outer = set.groups!.find(o => o === g || groups(o).some(([x]) => x === g))
  const rest = node(set, undefined, outer), so = g.mode === 'any' ? [] : (node({ ...g, not: false }, skip).all as Node[])
  return { all: [...(rest.all as Node[]), ...so] }
}
export const chosen = (v: View) => v.sets.filter(s => parts(s).length)
export function question(v: View) {
  const sets = chosen(v).map(s => node(s))
  return { filter: sets.length ? (sets.length === 1 ? sets[0] : { any: sets }) : null, q: v.q, sort: v.sort, desc: v.desc ?? !['title', 'name'].includes(v.sort), seed: v.seed }
}
/** Without anything chosen. What was typed and the order aren't filters, so they stay. */
export const cleared = (v: View): View => ({ ...blank(v.sort), q: v.q, desc: v.desc, seed: v.seed })
/** Includes or excludes something. Asking for what it already is takes it away. */
export function choose(s: Choice, c: Omit<Chip, 'not'>, not: boolean) {
  const old = s.chips.find(x => x.kind === c.kind && x.id === c.id)
  if (!old) s.chips.push({ kind: c.kind, id: c.id, name: c.name, not })
  else if (old.not === not) s.chips = s.chips.filter(x => x !== old)
  else old.not = not
}
/** Drops sets that became empty, except the one being edited. */
export function tidy(v: View) {
  if (v.sets.length < 2) return
  const keep = v.sets[v.cur]
  v.sets = v.sets.filter(s => s === keep || parts(s).length)
  v.cur = v.sets.indexOf(keep)
}
