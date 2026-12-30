/** What is chosen in the filter panel, and the question to the server it becomes. */
export type Kind = 'tags' | /** Of the scene a moment is in */ 'scene.tags' | 'performers' | /** Tags of someone in the scene */ 'performers.tags' | 'studio' | 'folder' | 'collections' | 'missing' | 'm.has' | 'w.type' | 'w.breasts' | 'w.butt' | 'w.shape' | 'w.hair'
/** `off` is switched off for a moment, to see what a filter does without it. It is never saved. */
export type Chip = { kind: Kind; id: number | string; name: string; not: boolean; off?: boolean }
export type RangeKey = 'min' | 'year' | 'stars' | 'wage' | 'wcm' | 'wcup' | 'whips' | 'mlen' | 'mat'
/** A condition on any field, with the text its chip shows. */
/** `invert` is part of what the condition says, such as a cover being there; `not` is turning the chip around. */
export type Cond = { field: string; op: string; value?: unknown; text: string; invert?: boolean; not?: boolean; off?: boolean }
/** The parts a set has one of. */
type Single = RangeKey | 'saved' | 'height' | 'unplayed' | 'fav'
export type Choice = { /** Of the single parts, which are switched off */ away?: Single[]; /** For a group as a whole */ off?: boolean; saved?: { name: string; filter: Node }; conds?: Cond[]; chips: Chip[]; any: Partial<Record<Kind, boolean>>; r: Partial<Record<RangeKey, [string, string]>>; height: number; unplayed: boolean; fav: boolean
  /** Groups inside this one. A group is chosen from the same things as a whole set. */ groups?: Choice[]
  /** For a group: any one of its parts is enough, and whether it is turned around. A set itself always needs all of them. */ mode?: 'any'; not?: boolean
  /** Where any one is enough: also each thing asked of a performer. Without it a performer has to fit all of those, as in groups from before. */ split?: boolean
  id?: number; /** Shown as one line in the panel */ folded?: boolean }
/** A result has to fit one of the sets completely. */
export type View = { q: string; sort: string; desc?: boolean; sets: Choice[]; cur: number; seed: number; /** The group that is being changed, by its id; else the set itself */ at?: number }
/** One thing that is chosen. Two can have the same text, such as a tag and a performer, so each has a key. */
export type Part = { key: string; text: string; not: boolean; drop: () => void; /** It is a whole group, with a place of its own in the panel */ group?: Choice; off?: boolean; /** Switches it off, or on again */ turn?: () => void; /** Why it can't find anything, whatever else is chosen */ wrong?: string
  /** It can be changed in the panel, where its key says */ edit?: boolean; /** The set or group it is in */ of?: Choice }

export const none = (): Choice => ({ chips: [], any: {}, r: {}, height: 0, unplayed: false, fav: false })
export const blank = (sort = 'date'): View => ({ q: '', sort, sets: [none()], cur: 0, seed: 7 })
export const RANGES: Record<RangeKey, [string, string]> = { mlen: ['Moment length', ' s'], mat: ['Moment starts at', ' min'], min: ['Length', ' min'], year: ['Year', ''], stars: ['My rating', '/10'], wage: ['Performer’s age', ''], wcm: ['Performer’s height', ' cm'], wcup: ['Performer’s cup', ''], whips: ['Performer’s hips', '″'] }
/** A range as text; an empty end is open. */
export const span = (name: string, unit: string, a: string | number, b: string | number) => (a !== '' && b !== '' ? `${name} ${a} to ${b}${unit}` : a !== '' ? `${name} ${a}${unit} or more` : `${name} up to ${b}${unit}`)
/** Steps as the server counts them. Sizes that hold the same share one. */
export const CUPS = ['AA', 'A', 'B', 'C', 'D', 'DD / E', 'DDD / F', 'G', 'H', 'I', 'J', 'K', 'L', 'M']
/** What a moment has of its own. */
export const MOMENT_HAS: Chip[] = [['end', 'An end'], ['title', 'A title']].map(([id, name]) => ({ kind: 'm.has', id, name, not: false }))
export const LACKS: Chip[] = [['studio', 'Studio'], ['performers', 'Performers'], ['tags', 'Tags'], ['date', 'Date'], ['production_date', 'Production date'], ['director', 'Director'], ['code', 'Code'], ['file', 'File'], ['collections', 'Collection']].map(([id, name]) => ({ kind: 'missing', id, name, not: false }))

// A scene has one studio, its file is in one folder, and a person one hair colour, so several of those always mean any of them.
export const alwaysAny = (kind: Kind) => kind === 'studio' || kind === 'folder' || kind === 'missing' || kind.startsWith('w.')
export const isAny = (s: Choice, kind: Kind) => alwaysAny(kind) || !!s.any[kind]
export const within = (s: Choice, kind: Kind) => s.chips.filter(c => c.kind === kind && !c.not)
const without = (s: Choice, kind: Kind) => s.chips.filter(c => c.kind === kind && c.not)

/** Everything chosen in a set, as text with a way to take it away. */
export function parts(s: Choice): Part[] {
  const single = (key: Single) => ({ key, off: !!s.away?.includes(key), turn: () => { s.away = s.away?.includes(key) ? s.away.filter(k => k !== key) : [...(s.away ?? []), key] } })
  const gone = (key: Single) => { s.away = s.away?.filter(k => k !== key) }
  const out: Part[] = s.chips.map(c => ({
    off: !!c.off, turn: () => { c.off = !c.off },
    key: c.kind + ':' + c.id,
    text: (c.kind.startsWith('w.') ? 'Performer: ' : c.kind === 'missing' ? 'Missing: ' : c.kind === 'folder' ? 'Folder: ' : c.kind === 'collections' ? 'Collection: ' : c.kind === 'scene.tags' ? 'Scene: ' : c.kind === 'performers.tags' ? 'Performer with ' : c.kind === 'm.has' ? 'Moment with ' + c.name.toLowerCase() : '') + (c.kind === 'm.has' ? '' : c.name), not: c.not,
    edit: true, of: s, drop: () => { s.chips = s.chips.filter(x => x !== c) },
  }))
  if (s.saved) out.unshift({ ...single('saved'), text: s.saved.name, not: false, drop: () => { gone('saved'); delete s.saved } })
  for (const k of Object.keys(RANGES) as RangeKey[]) {
    const [name, unit] = RANGES[k], [a, b] = (s.r[k] ?? ['', '']).map(v => (v !== '' && k === 'wcup' ? CUPS[+v] : v))
    if (a || b) out.push({ ...single(k), text: span(name, unit, a, b), not: false, edit: true, of: s, drop: () => { gone(k); delete s.r[k] }, ...(backwards(s.r[k]!) ? { wrong: BACKWARDS } : {}) })
  }
  if (s.height) out.push({ ...single('height'), text: s.height >= 2000 ? '4K' : `${s.height}p or better`, not: false, edit: true, of: s, drop: () => { gone('height'); s.height = 0 } })
  if (s.unplayed) out.push({ ...single('unplayed'), text: 'Not watched yet', not: false, edit: true, of: s, drop: () => { gone('unplayed'); s.unplayed = false } })
  if (s.fav) out.push({ ...single('fav'), text: 'Favourites', not: false, edit: true, of: s, drop: () => { gone('fav'); s.fav = false } })
  for (const [i, c] of (s.conds ?? []).entries()) out.push({ key: 'cond:' + i, edit: true, of: s, off: !!c.off, turn: () => { c.off = !c.off }, ...(c.op === 'between' && backwards(c.value as unknown[]) ? { wrong: BACKWARDS } : {}), text: c.text, not: !!c.not, drop: () => { s.conds = s.conds!.filter(x => x !== c) } })
  for (const g of s.groups ?? []) if (parts(g).length) out.push({ key: 'group:' + g.id, off: !!g.off, turn: () => { g.off = !g.off }, text: say(g), not: !!g.not, group: g, edit: true, of: s, drop: () => { s.groups = s.groups!.filter(x => x !== g) } })
  return out
}
const PERSON: RangeKey[] = ['wage', 'wcm', 'wcup', 'whips'], isPerson = (key: string) => key.startsWith('w.') || (PERSON as string[]).includes(key)
const apart = (s: Choice) => s.mode === 'any' && !!s.split
/** Things with "and" or "or" between them. Those inside belong together first. */
export type Joined = { by: 'and' | 'or'; all: (Part | Joined)[] }
/** How what is chosen in a set goes together, the same way as `node` asks for it. Its groups have a place of their own, so they are left out. */
export function joined(s: Choice, some = parts(s).filter(p => !p.group)): Joined {
  const by = s.mode === 'any' ? 'or' : 'and', whole: Joined = { by, all: [] }, /** One and the same performer has to fit all of this */ someone: Joined = { by: 'and', all: [] }, lists = new Map<string, Joined>()
  for (const p of some) {
    const kind = p.key.split(':')[0] as Kind, person = isPerson(p.key) && !apart(s)
    const into = person ? someone : whole
    if (person && !someone.all.length) whole.all.push(someone)
    if (p.not || !p.key.includes(':') || !isAny(s, kind)) { into.all.push(p); continue }
    let list = lists.get(kind)
    if (!list) { lists.set(kind, (list = { by: 'or', all: [] })); into.all.push(list) }
    list.all.push(p)
  }
  // One thing needs no word, and what is joined alike needs no second frame.
  const plain = (j: Joined): Joined => ({ by: j.by, all: j.all.flatMap(x => { if (!('all' in x)) return [x]; const y = plain(x); return y.all.length < 2 || y.by === j.by ? y.all : [y] }) })
  const all = plain(whole), one = all.all[0]
  return all.all.length === 1 && 'all' in one && !s.groups?.length ? one : all
}
const BACKWARDS = 'The first is more than the last, so nothing fits'
const backwards = ([a, b]: unknown[]) => a !== '' && b !== '' && (typeof a === 'string' && Number.isNaN(+a) ? a > String(b) : +(a as number) > +(b as number))
/** Whether it asks for anything. An empty group doesn't, and neither does one with everything in it switched off. */
export const filled = (s: Choice): boolean => parts(s).some(p => !p.off && (!p.group || filled(p.group)))
/** Without what is switched off: as if that had never been chosen, also in a group where any is enough or that is turned around. */
function active(s: Choice): Choice {
  const has = (k: Single) => !s.away?.includes(k)
  return { ...s, saved: has('saved') ? s.saved : undefined, chips: s.chips.filter(c => !c.off), conds: s.conds?.filter(c => !c.off), r: Object.fromEntries(Object.entries(s.r).filter(([k]) => has(k as RangeKey))), height: has('height') ? s.height : 0, unplayed: has('unplayed') && s.unplayed, fav: has('fav') && s.fav, groups: s.groups?.filter(g => !g.off) }
}
/** With everything switched on again, and no group being changed: what may be saved. */
export function whole(v: View): View {
  const on = ({ away: _, off: __, ...s }: Choice): Choice => ({ ...s, chips: s.chips.map(({ off: _, ...c }) => c), ...(s.conds ? { conds: s.conds.map(({ off: _, ...c }) => c) } : {}), ...(s.groups ? { groups: s.groups.map(on) } : {}) })
  const { at: _, ...rest } = v
  return { ...rest, sets: v.sets.map(on) }
}
/** Every part that is switched off, also those in groups. */
export const switchedOff = (s: Choice): Part[] => parts(s).flatMap(p => (p.off ? [p] : p.group ? switchedOff(p.group) : []))
/** What is chosen in a group, in words, without saying whether it is turned around. */
export function say(s: Choice): string {
  const text = (x: Part | Joined): string => ('all' in x ? (x.all.length === 1 ? text(x.all[0]) : `(${x.all.map(text).join(` ${x.by} `)})`) : (x.not ? 'not ' : '') + x.text)
  const all = joined(s, parts(s).filter(p => !p.off))
  return all.all.length ? text(all) : '(nothing, all of it is off)'
}
/** Every group in it, also those inside others, with how deep each is. */
export const groups = (s: Choice, depth = 1): [Choice, number][] => (s.groups ?? []).flatMap(g => [[g, depth] as [Choice, number], ...groups(g, depth + 1)])
/** Groups inside groups: enough for anyone, and well within what the server takes. */
export const DEEPEST = 5
/** What the panel's choices go into: the group being changed, or the set. */
export const target = (v: View): Choice => (v.at != null ? groups(v.sets[v.cur]).find(([g]) => g.id === v.at)?.[0] : undefined) ?? v.sets[v.cur]
/** Puts an empty group in what is being changed, and goes on in it. Two parts of a set both have to fit, so a group starts with any. */
export function addGroup(v: View) {
  const id = freshId(v), into = target(v)
  into.groups = [...(into.groups ?? []), { ...none(), id, mode: 'any', split: true }]; v.at = id
}
/** A group where any one is enough, and nothing more: it is shown as choices with "or" between them. */
export const plain = (g: Choice) => g.mode === 'any' && !g.not && !g.groups?.length
const freshId = (v: View) => 1 + Math.max(0, ...v.sets.flatMap(s => groups(s)).map(([g]) => g.id!))
const RANGE_KEYS = Object.keys(RANGES) as RangeKey[]
/** Some parts of a set. Conditions are named by their place, which changes when others go, so they are here themselves. */
type Some = { keys: Set<string>; conds: Cond[] }
/** Moves these parts of a set out of it, as they are. */
function take(s: Choice, { keys, conds }: Some): Choice {
  const out = none(), away = new Set(s.away), split = <T,>(l: T[], is: (x: T, i: number) => boolean) => [l.filter(is), l.filter((x, i) => !is(x, i))]
  ;[out.chips, s.chips] = split(s.chips, c => keys.has(c.kind + ':' + c.id))
  if (s.conds) [out.conds, s.conds] = split(s.conds, c => conds.includes(c))
  if (s.groups) [out.groups, s.groups] = split(s.groups, g => keys.has('group:' + g.id))
  for (const k of RANGE_KEYS) if (keys.has(k) && s.r[k]) { out.r[k] = s.r[k]; delete s.r[k] }
  if (keys.has('height')) { out.height = s.height; s.height = 0 }
  if (keys.has('unplayed')) { out.unplayed = s.unplayed; s.unplayed = false }
  if (keys.has('fav')) { out.fav = s.fav; s.fav = false }
  if (keys.has('saved') && s.saved) { out.saved = s.saved; delete s.saved }
  const off = [...away].filter(k => keys.has(k)); if (off.length) { out.away = off; s.away = s.away!.filter(k => !keys.has(k)) }
  return out
}
const someone = (s: Choice) => s.chips.some(c => c.kind.startsWith('w.')) || PERSON.some(k => s.r[k]?.some(v => v !== ''))
/** Whether one performer has to fit more than one thing in it. */
const crew = (s: Choice) => { const j = joined({ ...s, mode: undefined }, parts(s).filter(p => isPerson(p.key))); return j.by === 'and' && j.all.length > 1 }
/** Whether two hold something there is one of in a set, such as a length, or are about two people. */
const clash = (a: Choice, b: Choice) => RANGE_KEYS.some(k => a.r[k] && b.r[k]) || !!(a.height && b.height || a.unplayed && b.unplayed || a.fav && b.fav || a.saved && b.saved) || b.mode === 'any' && someone(a) && someone(b) && (!b.split || crew(a))
/** Puts what was taken in another set. What can't be beside what is there becomes a group of its own in it. */
function pour(v: View, x: Choice, to: Choice) {
  if (clash(x, to)) { to.groups = [...(to.groups ?? []), { ...x, id: freshId(v), mode: undefined, not: undefined }]; return }
  if (to.mode === 'any' && someone(x) && !someone(to)) to.split = !crew(x) || undefined
  to.chips.push(...x.chips.filter(c => !to.chips.some(o => o.kind === c.kind && o.id === c.id)))
  if (x.conds?.length) to.conds = [...(to.conds ?? []), ...x.conds]
  if (x.groups?.length) to.groups = [...(to.groups ?? []), ...x.groups]
  Object.assign(to.r, x.r)
  if (x.height) to.height = x.height
  if (x.unplayed) to.unplayed = true
  if (x.fav) to.fav = true
  if (x.saved) to.saved = x.saved
  if (x.away?.length) to.away = [...(to.away ?? []), ...x.away]
}
/** What moves along with one that is chosen: a list where any is enough as a whole, and all that is asked of one performer. */
function along(s: Choice, x: Part | Joined, alone = apart(s)): Some {
  const of = (y: Part | Joined): string[] => ('all' in y ? y.all.flatMap(of) : isPerson(y.key) && !alone ? parts(s).map(p => p.key).filter(isPerson) : [y.key]), keys = new Set(of(x))
  return { keys, conds: (s.conds ?? []).filter((_, i) => keys.has('cond:' + i)) }
}
/** Only things asked of a performer. Beside each other each can be turned by itself. */
const people = (x: Part | Joined): boolean => ('all' in x ? x.all.every(people) : isPerson(x.key))
/** One of these is enough from now on, instead of each of them: they go in a group, that of either if it has one. Alone, it is a group others can be added to. */
export function either(v: View, s: Choice, a: Part | Joined, b?: Part | Joined): Choice {
  const own = (x?: Part | Joined) => (x && !('all' in x) && x.group && plain(x.group) && !x.off ? x.group : undefined), old = own(b) ?? own(a), into: Choice = old ?? { ...none(), id: freshId(v), mode: 'any', split: true }
  const alone = people(a) && (!b || people(b))
  const moved = [a, b].filter(x => !!x && own(x) !== into).map(x => ({ g: own(x), some: along(s, x!, alone) })).flatMap(({ g, some }) => {
    const out = take(s, some)
    // What was a group itself goes in one by one.
    return g ? joined(g).all.map(y => along(g, y)).map(y => take(g, y)) : [out]
  })
  if (!old) s.groups = [...(s.groups ?? []), into]
  for (const x of moved) pour(v, x, into)
  into.folded = undefined
  return into
}
/** Each of them has to fit again: what is in the group goes back beside the rest. */
export function each(v: View, s: Choice, g: Choice) {
  s.groups = s.groups!.filter(x => x !== g)
  pour(v, { ...g, id: undefined, mode: undefined }, s)
}
/** Each thing asked of a performer is enough by itself from now on, instead of all of them together. */
export function loosen(g: Choice) { g.split = true }
export function dropGroup(v: View, id: number) {
  const without = (s: Choice) => { if (s.groups) { s.groups = s.groups.filter(g => g.id !== id); s.groups.forEach(without) } }
  v.sets.forEach(without)
  if (v.at != null && !groups(v.sets[v.cur]).some(([g]) => g.id === v.at)) v.at = undefined
}
/** Ends changing a group: those left empty go, and what is alone where any is enough needs no group. */
export function closeGroup(v: View) {
  const without = (s: Choice) => { if (s.groups) { s.groups.forEach(without); s.groups = s.groups.filter(g => parts(g).length); if (s.mode !== 'any') for (const g of s.groups) if (plain(g) && !g.off && parts(g).length === 1 && !clash(g, s)) each(v, s, g) } }
  v.sets.forEach(without); v.at = undefined
}

export type Node = Record<string, unknown>
type Asked = Record<string, unknown>
/** What is asked of one performer in two places, as one question. Nothing if both ask for the same thing, such as two ages. */
function both(a: Asked, b: Asked): Asked | null {
  const out = { ...a }
  for (const [k, v] of Object.entries(b)) {
    if (!(k in out)) { out[k] = v; continue }
    if (k !== 'in' && k !== 'out') return null
    const x = out[k] as Asked, y = v as Asked
    if (Object.keys(y).some(z => z in x)) return null
    out[k] = { ...x, ...y }
  }
  return out
}
/** A set or group as a condition. `skip` leaves out what is chosen of one kind, and `but` a group, for counting what else could be. */
export function node(all: Choice, skip?: Kind, but?: Choice, /** What is asked of a performer beside this group: it is about the same one */ who?: Asked): Node {
  const s = active(all)
  // What belongs together, such as the two ends of a range, stays together when any one part is enough.
  const units: Node[][] = [], add = (...n: (Node | false | 0 | '')[]) => { const some = n.filter(Boolean) as Node[]; if (some.length) units.push(some) }
  const is = (field: string, op: string, value: unknown): Node => ({ field, op, value })
  if (s.saved) add(s.saved.filter)
  const ids = (field: Kind, value: unknown[]) => ({ field, op: 'any', value, children: field !== 'performers' && field !== 'collections' })
  for (const kind of ['tags', 'scene.tags', 'performers', 'performers.tags', 'studio', 'folder', 'collections'] as const) {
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
  // One and the same performer has to fit all of this, unless each is enough.
  const asked: Asked[] = []
  for (const not of [false, true]) {
    const some: Record<string, unknown[]> = {}
    for (const c of s.chips) if (c.kind.startsWith('w.') && c.not === not) (some[c.kind.slice(2)] ??= []).push(c.id)
    for (const [k, ids] of Object.entries(some)) for (const v of not ? ids.map(i => [i]) : [ids]) asked.push({ [not ? 'out' : 'in']: { [k]: v } })
  }
  for (const [k, name] of [['wage', 'age'], ['wcm', 'cm'], ['wcup', 'cup'], ['whips', 'hips']] as const) if (r(k).some(v => v !== '')) asked.push({ [name]: r(k).map(v => (v === '' ? null : +v)) })
  const w: Asked = {}
  if (apart(s)) for (const one of asked) add({ performer: (who && both(who, one)) || one })
  else {
    for (const one of asked) for (const [k, v] of Object.entries(one)) if (k === 'in' || k === 'out') { const all = (w[k] ??= {}) as Record<string, unknown[]>; for (const [z, ids] of Object.entries(v as Record<string, unknown[]>)) all[z] = [...(all[z] ?? []), ...ids] } else w[k] = v
    if (asked.length) add({ performer: w })
  }
  for (const c of s.conds ?? []) { const one = { field: c.field, op: c.op, ...('value' in c ? { value: c.value } : {}) }; add(!c.invert !== !c.not ? { not: one } : one) }
  for (const g of s.groups ?? []) if (g !== but && filled(g)) add(node(g, undefined, undefined, s.mode !== 'any' && !g.not && asked.length ? w : undefined))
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
  const sets = v.sets.filter(filled).map(s => node(s))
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
