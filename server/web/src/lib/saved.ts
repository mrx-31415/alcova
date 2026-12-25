import { api, type Schemas } from './api'
import { blank, filled, node, none, question, whole, type Choice, type Cond, type View } from './filter'
import { app } from './state.svelte'
import { untested, type Test } from './conditions'
import { body, keep as keepPeople, people, SORTS as peopleSorts, type Details } from './people.svelte'
import { keep as keepTags, look, SORTS as tagSorts } from './tags.svelte'
import { ONLY, open, USES, type Span } from './tag-filter'
import * as studio from './studio-filter'
import { keep as keepStudios, look as studios } from './studios.svelte'

export type Page = 'scenes' | 'markers' | 'performers' | 'tags' | 'studios'
export type Saved = Schemas['SavedFilter']

const theirs = (scene: Choice) => (filled(scene) ? { in_scenes: node(scene) } : {}), editor = (scene: Choice) => (filled(scene) ? { editor: { scene } } : {})
export function current(page: Page) {
  if (page === 'performers') return { query: body(), ...editor(people.scene) }
  if (page === 'tags') {
    const { q, sort, desc, group, cats, only, under, above, view, bycat } = look, uses = Object.fromEntries(Object.entries(look.uses).filter(([, s]) => !open(s)))
    // What isn't chosen is left out, so filters saved before there was such a choice stay the same.
    return { query: { q, sort, group, cats, only, view, bycat, ...(desc == null ? {} : { desc }), ...(under.length ? { under } : {}), ...(above.length ? { above } : {}), ...(Object.keys(uses).length ? { uses } : {}), ...theirs(look.scene) }, ...editor(look.scene) }
  }
  if (page === 'studios') return { query: { q: app.studio, sort: studios.sort, only: studios.only, uses: Object.fromEntries(Object.entries(studios.uses).filter(([, s]) => !open(s))), ...theirs(studios.scene) }, ...editor(studios.scene) }
  // What is only switched off to look around is saved as it is with it on.
  const all = whole(app.view)
  return { query: question(all), editor: all }
}

const unsupported = () => { throw new Error('This filter uses choices that this page doesn’t support yet. Your current filters are unchanged.') }
const strings = (a: unknown): a is string[] => Array.isArray(a) && a.every(x => typeof x === 'string')

const ids = (a: unknown): a is number[] => Array.isArray(a) && a.every(x => Number.isInteger(x))
const spans = (a: unknown, known: object = USES): a is Record<string, Span> => !!a && typeof a === 'object' && Object.entries(a).every(([k, s]) => k in known && s && typeof s === 'object' && Object.entries(s).every(([e, n]) => (e === 'from' || e === 'to') && typeof n === 'number'))

const choice = (s: unknown): s is Choice => {
  const c = s as Choice
  return !!c && !!c.any && !!c.r && Array.isArray(c.chips) && c.chips.every(c => typeof c.name === 'string' && typeof c.kind === 'string') &&
    (c.conds == null || (Array.isArray(c.conds) && c.conds.every(c => typeof c?.field === 'string' && typeof c.op === 'string' && typeof c.text === 'string'))) &&
    (c.groups == null || (Array.isArray(c.groups) && c.groups.every(g => choice(g) && Number.isInteger(g.id))))
}

const sorted = (_: string, value: unknown) => value && typeof value === 'object' && !Array.isArray(value)
  ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => a.localeCompare(b))) : value
const same = (a: unknown, b: unknown) => JSON.stringify(a, sorted) === JSON.stringify(b, sorted)

/** What was chosen of their scenes. One made elsewhere, or by an older version, is kept as a whole. */
function sceneOf(row: Saved, asked: unknown): Choice {
  if (!asked) return none()
  const kept = structuredClone((row.editor as { scene?: unknown } | null | undefined)?.scene)
  return choice(kept) && same(node(kept), asked) ? kept : { ...none(), saved: { name: row.name, filter: asked as Record<string, unknown> } }
}
/** Refused by the server if it makes no sense. */
const tried = async (in_scenes: unknown) => { if (in_scenes) await api.post('/scenes/query', { filter: in_scenes, limit: 1 }) }

/** Prepare before changing the page. A saved query can also come from Stash or an API client. */
export async function prepare(row: Saved) {
  const { page, name } = row
  const query: Record<string, unknown> = structuredClone(row.query)
  const { q = '', sort = page === 'scenes' || page === 'markers' ? 'created_at' : page === 'performers' ? 'scenes' : 'name', filter, desc, seed, in_scenes, ...rest } = query
  if (typeof q !== 'string' || typeof sort !== 'string') return unsupported()
  if (page === 'tags') {
    const { group = '', cats = [], only = [], under = [], above = [], uses = {}, view = 'groups', bycat = true } = rest
    if (filter && JSON.stringify(filter) !== '{"all":[]}') return unsupported()
    if (!strings(cats) || !strings(only) || !only.every(v => v in ONLY) || !ids(under) || !ids(above) || !spans(uses) || typeof group !== 'string' ||
      (view !== 'groups' && view !== 'tree') || typeof bycat !== 'boolean' || !tagSorts.some(([k]) => k === sort) ||
      (desc != null && typeof desc !== 'boolean') || Object.keys(rest).some(k => !['group','cats','only','under','above','uses','view','bycat'].includes(k))) return unsupported()
    await tried(in_scenes); const scene = sceneOf(row, in_scenes)
    return () => { Object.assign(look, { scene, q, sort, desc: desc === (sort !== 'name') ? undefined : desc ?? undefined, group, cats, only, under, above, uses, view, bycat, open: [] }); keepTags() }
  }
  if (page === 'studios') {
    const { only = [], uses = {} } = rest
    if ((filter && JSON.stringify(filter) !== '{"all":[]}') || (sort !== 'scenes' && sort !== 'name') || (desc != null && desc !== (sort !== 'name')) || !strings(only) || !only.every(v => v in studio.ONLY) || !spans(uses, studio.USES) ||
      Object.keys(rest).some(k => !['only', 'uses'].includes(k))) return unsupported()
    await tried(in_scenes); const scene = sceneOf(row, in_scenes)
    return () => { app.studio = q; Object.assign(studios, { scene, sort, only, uses }); keepStudios() }
  }
  if (page === 'performers') {
    const { favorites = false, gender, limit, offset, ...f } = rest
    const order = sort === 'my.rating' ? 'rating' : sort === 'created_at' ? 'added' : sort
    if (!peopleSorts.some(([k]) => k === order) || (desc != null && typeof desc !== 'boolean')) return unsupported()
    let loved = favorites
    if (filter) {
      const conditions = (filter as { all?: { field: string; op: string; value: unknown }[] }).all
      if (!Array.isArray(conditions) || Object.keys(filter).length !== 1) return unsupported()
      for (const c of conditions) {
        if (c.field === 'my.favorite' && c.op === 'eq' && c.value === true) loved = true
        else {
          const key = c.field === 'my.rating' ? 'rating' : c.field
          if (!['age', 'height_cm', 'scenes', 'rating'].includes(key) || key in f) return unsupported()
          if (c.op === 'between' && Array.isArray(c.value) && c.value.length === 2) f[key] = { from: c.value[0], to: c.value[1] }
          else if (typeof c.value === 'number' && c.op === 'eq') f[key] = { from: c.value, to: c.value }
          else if (typeof c.value === 'number' && c.op === 'gt') f[key] = { from: Math.floor(c.value) + 1 }
          else if (typeof c.value === 'number' && c.op === 'lt') f[key] = { to: Math.ceil(c.value) - 1 }
          else return unsupported()
        }
      }
    }
    let own: Cond[] | undefined
    if (f.custom != null) { const l = Array.isArray(f.custom) ? (f.custom as Test[]).map(untested) : [null]; if (l.some(c => !c)) return unsupported(); own = l as Cond[] }
    if (typeof loved !== 'boolean' || (gender != null && !strings(gender))) return unsupported()
    const who = gender?.[0] === 'NONE' ? [] : gender ?? null
    await api.post('/performers/query', { q, sort: order, desc, favorites: loved, gender, in_scenes, ...f, limit: 1 })
    const scene = sceneOf(row, in_scenes)
    return () => { Object.assign(people, { q, sort: order, desc: desc ?? undefined, loved, who, scene, f: (own ? { ...f, custom: own } : f) as Details }); keepPeople() }
  }
  if (in_scenes || Object.keys(rest).some(k => k !== 'limit' && k !== 'offset')) return unsupported()
  const v = blank(sort)
  v.q = q
  if (typeof desc === 'boolean') v.desc = desc
  if (typeof seed === 'number') v.seed = seed
  if (row.editor) {
    const editor = structuredClone(row.editor) as unknown as View
    if (!Array.isArray(editor.sets) || !Number.isInteger(editor.cur) || !editor.sets[editor.cur] ||
      !editor.sets.every(choice)) return unsupported()
    v.sets = whole({ ...v, sets: editor.sets }).sets
    v.cur = editor.cur
  } else if (filter && JSON.stringify(filter) !== '{"all":[]}') {
    v.sets[0].saved = { name, filter: filter as Record<string, unknown> }
  }
  // Clients may have saved an older editor shape. Never silently broaden the saved query.
  if (row.editor && !same(question(v).filter, filter)) return unsupported()
  await api.post(page === 'markers' ? '/moments/query' : '/scenes/query', { ...question(v), limit: 1 })
  return () => app.applyFilter(v)
}
