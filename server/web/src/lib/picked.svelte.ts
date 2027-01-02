import { CUPS, none, parts, span, type Choice, type Cond, type Part } from './filter'
import { GENDERS } from './people'
import { keep as keepPeople, LACKS, people, type Details, type Range } from './people.svelte'
import { byId, keep as keepTags, look } from './tags.svelte'
import { ONLY, open, USES, type Uses } from './tag-filter'
import * as studio from './studio-filter'
import { keep as keepStudios, look as studios } from './studios.svelte'
/** What is chosen on Performers, on Tags and on Studios, as text with a way to take it away, as parts() in filter.ts does for scenes. */
const RANGES: Record<string, [string, string]> = { age: ['Age', ''], photo_size: ['Photo size', ' px'], height_cm: ['Height', ' cm'], weight_kg: ['Weight', ' kg'], bust: ['Bust', '″'], cup: ['Cup', ''], waist: ['Waist', '″'], hips: ['Hips', '″'], scenes: ['Scenes', ''], rating: ['My rating', '/10'], sparks: ['Sparks', ''], active: ['Active in', ''] }
const LISTS: Record<string, string> = { breast_type: 'Breasts', breasts: 'Breast size', butt: 'Butt', shape: 'Shape', build: 'Height group', hair: 'Hair', eyes: 'Eyes', ethnicity: 'Ethnicity', country: 'Country', missing: 'Missing' }
const YES: Record<string, [string, string]> = { photo_size_unknown: ['Photo size unknown', 'Exclude photos of unknown size'], tattoos: ['Tattoos', 'No tattoos'], piercings: ['Piercings', 'No piercings'], alive: ['Alive', 'Died'], linked: ['Linked to a database', 'Not linked to a database'], photo: ['Has a photo', 'No photo'] }
/** Names of tags that performers have; a choice is kept as its number. */
export const tagNames = $state<Record<number, string>>({})
const land = new Intl.DisplayNames(['en'], { type: 'region' })
export const country = (c: string) => { try { return /^[A-Z]{2}$/.test(c) ? land.of(c) ?? c : c } catch { return c } }
/** What a scene of theirs has to fit. */
const ofScene = (scene: Choice, keep: () => void) => parts(scene).map((p): Part => ({ key: 'in.' + p.key, text: 'Scene: ' + p.text, not: p.not, edit: p.edit, drop: () => { p.drop(); keep() } }))
/** The genders shown, or those left out if that is shorter. */
function who(shown: string[]) {
  const names = (yes: boolean) => GENDERS.filter(([g]) => shown.includes(g) === yes).map(([, t], i) => (i ? t.toLowerCase() : t))
  const on = names(true), off = names(false)
  return !on.length ? 'Gender not known' : !off.length ? 'All genders' : on.length <= off.length ? on.join(', ') : 'Not ' + off.join(', ').toLowerCase()
}
export function peopleParts(): Part[] {
  const out: Part[] = [], add = (key: string, text: string, drop: () => void) => out.push({ key, text, not: false, edit: true, drop: () => { drop(); keepPeople() } })
  if (people.loved) add('loved', 'Favourites', () => { people.loved = false })
  if (people.who) add('who', who(people.who), () => { people.who = null })
  for (const [k, v] of Object.entries(people.f) as [keyof Details, unknown][]) {
    const without = () => { const { [k]: _, ...rest } = people.f; people.f = rest }
    if (k === 'custom') (v as Cond[]).forEach((c, i) => out.push({ key: `custom:${i}`, text: c.text, not: !!c.not, edit: true, drop: () => { const left = people.f.custom!.filter((_, j) => j !== i); if (left.length) people.f = { ...people.f, custom: left }; else without(); keepPeople() } }))
    else if (Array.isArray(v)) for (const x of v as (string | number)[]) add(`${k}:${x}`, k === 'tags' ? tagNames[+x] ?? `Tag ${x}` : `${LISTS[k] ?? k}: ${k === 'country' ? country(String(x)) : k === 'missing' ? LACKS.find(([l]) => l === x)?.[1] ?? x : x}`, () => { const left = (people.f[k] as unknown[]).filter(y => y !== x); if (left.length) people.f = { ...people.f, [k]: left }; else without() })
    else if (v != null && typeof v === 'object') {
      const end = (n?: number | null) => (n == null ? '' : k === 'cup' ? CUPS[n] ?? n : k === 'rating' ? n / 10 : n), a = end((v as Range).from), b = end((v as Range).to)
      if (a !== '' || b !== '') add(k, span(...(RANGES[k] ?? [k, '']), a, b), without)
    } else if (v != null) add(k, YES[k]?.[v ? 0 : 1] ?? `${k}: ${v}`, without)
  }
  return [...out, ...ofScene(people.scene, keepPeople)]
}
export const clearPeople = () => { people.loved = false; people.who = null; people.f = {}; people.scene = none(); keepPeople() }
export function tagParts(): Part[] {
  const out = (k: 'only' | 'cats', name: (v: string) => string): Part[] => look[k].map(v => ({ key: `${k}:${v}`, text: name(v), not: false, edit: true, drop: () => { look[k] = look[k].filter(x => x !== v); keepTags() } }))
  const names = look.under.length + look.above.length ? byId() : new Map<number, { name: string }>()
  const of = (k: 'under' | 'above', word: string): Part[] => look[k].map(id => ({ key: `${k}:${id}`, text: `${word} ${names.get(id)?.name ?? `tag ${id}`}`, not: false, edit: true, drop: () => { look[k] = look[k].filter(x => x !== id); keepTags() } }))
  const uses = (Object.keys(USES) as Uses[]).filter(k => !open(look.uses[k])).map((k): Part => ({ key: k, text: span(USES[k][0], '', look.uses[k]!.from ?? '', look.uses[k]!.to ?? ''), not: false, edit: true, drop: () => { const { [k]: _, ...rest } = look.uses; look.uses = rest; keepTags() } }))
  return [...out('only', v => ONLY[v]?.[0] ?? v), ...of('under', 'Below'), ...of('above', 'Above'), ...uses, ...out('cats', v => (v ? `Category: ${v}` : 'Category: none')), ...ofScene(look.scene, keepTags)]
}
export function studioParts(): Part[] {
  const only = studios.only.map((v): Part => ({ key: 'only:' + v, text: studio.ONLY[v]?.[0] ?? v, not: false, edit: true, drop: () => { studios.only = studios.only.filter(x => x !== v); keepStudios() } }))
  const uses = (Object.keys(studio.USES) as studio.Uses[]).filter(k => !open(studios.uses[k])).map((k): Part => ({ key: k, text: span(studio.USES[k][0], '', studios.uses[k]!.from ?? '', studios.uses[k]!.to ?? ''), not: false, edit: true, drop: () => { const { [k]: _, ...rest } = studios.uses; studios.uses = rest; keepStudios() } }))
  return [...only, ...uses, ...ofScene(studios.scene, keepStudios)]
}
