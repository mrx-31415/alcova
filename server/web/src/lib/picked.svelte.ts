import { CUPS, span, type Part } from './filter'
import { GENDERS } from './people'
import { keep as keepPeople, LACKS, people, type Details, type Range } from './people.svelte'
import { keep as keepTags, look, ONLY } from './tags.svelte'
/** What is chosen on Performers and on Tags, as text with a way to take it away, as parts() in filter.ts does for scenes. */
const RANGES: Record<string, [string, string]> = { age: ['Age', ''], height_cm: ['Height', ' cm'], weight_kg: ['Weight', ' kg'], bust: ['Bust', '″'], cup: ['Cup', ''], waist: ['Waist', '″'], hips: ['Hips', '″'], scenes: ['Scenes', ''], rating: ['My rating', '/10'], active: ['Active in', ''] }
const LISTS: Record<string, string> = { breast_type: 'Breasts', breasts: 'Breast size', butt: 'Butt', shape: 'Shape', build: 'Height group', hair: 'Hair', eyes: 'Eyes', ethnicity: 'Ethnicity', country: 'Country', missing: 'Missing' }
const YES: Record<string, [string, string]> = { tattoos: ['Tattoos', 'No tattoos'], piercings: ['Piercings', 'No piercings'], alive: ['Alive', 'Died'], linked: ['Linked to a database', 'Not linked to a database'], photo: ['Has a photo', 'No photo'] }
/** Names of tags that performers have; a choice is kept as its number. */
export const tagNames = $state<Record<number, string>>({})
const land = new Intl.DisplayNames(['en'], { type: 'region' })
export const country = (c: string) => { try { return /^[A-Z]{2}$/.test(c) ? land.of(c) ?? c : c } catch { return c } }
/** The genders shown, or those left out if that is shorter. */
function who(shown: string[]) {
  const names = (yes: boolean) => GENDERS.filter(([g]) => shown.includes(g) === yes).map(([, t], i) => (i ? t.toLowerCase() : t))
  const on = names(true), off = names(false)
  return !on.length ? 'Gender not known' : !off.length ? 'All genders' : on.length <= off.length ? on.join(', ') : 'Not ' + off.join(', ').toLowerCase()
}
export function peopleParts(): Part[] {
  const out: Part[] = [], add = (key: string, text: string, drop: () => void) => out.push({ key, text, not: false, drop: () => { drop(); keepPeople() } })
  if (people.loved) add('loved', 'Favourites', () => { people.loved = false })
  if (people.who) add('who', who(people.who), () => { people.who = null })
  for (const [k, v] of Object.entries(people.f) as [keyof Details, unknown][]) {
    const without = () => { const { [k]: _, ...rest } = people.f; people.f = rest }
    if (Array.isArray(v)) for (const x of v as (string | number)[]) add(`${k}:${x}`, k === 'tags' ? tagNames[+x] ?? `Tag ${x}` : `${LISTS[k] ?? k}: ${k === 'country' ? country(String(x)) : k === 'missing' ? LACKS.find(([l]) => l === x)?.[1] ?? x : x}`, () => { const left = (people.f[k] as unknown[]).filter(y => y !== x); if (left.length) people.f = { ...people.f, [k]: left }; else without() })
    else if (v != null && typeof v === 'object') {
      const end = (n?: number | null) => (n == null ? '' : k === 'cup' ? CUPS[n] ?? n : k === 'rating' ? n / 10 : n), a = end((v as Range).from), b = end((v as Range).to)
      if (a !== '' || b !== '') add(k, span(...(RANGES[k] ?? [k, '']), a, b), without)
    } else if (v != null) add(k, YES[k]?.[v ? 0 : 1] ?? `${k}: ${v}`, without)
  }
  return out
}
export const clearPeople = () => { people.loved = false; people.who = null; people.f = {}; keepPeople() }
export function tagParts(): Part[] {
  const out = (k: 'only' | 'cats', name: (v: string) => string): Part[] => look[k].map(v => ({ key: `${k}:${v}`, text: name(v), not: false, drop: () => { look[k] = look[k].filter(x => x !== v); keepTags() } }))
  return [...out('only', v => ONLY.find(([o]) => o === v)?.[1] ?? v), ...out('cats', v => (v ? `Category: ${v}` : 'Category: none'))]
}
