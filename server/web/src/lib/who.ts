import type { Schemas } from './api'
import { GENDERS } from './people'
/** Out of whom the two are chosen, in every mode. */
export type Who = { base: 'all' | 'loved' | 'others' | 'rated' | 'unrated'; gender: string; scenes: number; /** The filters of the list of performers, as they were when they were taken over */ as: { words: string; body: object } | null }
export const everyone = (): Who => ({ base: 'all', gender: '', scenes: 1, as: null })
const NAMES = { all: 'Everyone', loved: 'Favourites', others: 'Not favourites', rated: 'Rated', unrated: 'Not rated' }
export function whoSays(w: Who) {
  const more = [GENDERS.find(([g]) => g === w.gender)?.[1], w.scenes > 1 && `${w.scenes}+ scenes`, w.as?.words].filter(Boolean)
  return [...(w.base === 'all' && more.length ? [] : [NAMES[w.base]]), ...more].join(' · ')
}
/** The question for the server. */
export function whoAsks(kind: Schemas['PickKind'], w: Who): Schemas['ChooseFrom'] {
  const as = { ...(w.as?.body ?? {}), ...(w.gender ? { gender: [w.gender] } : {}) }
  return { kind, favorite: w.base === 'loved' ? true : w.base === 'others' ? false : null, rated: w.base === 'rated' ? true : w.base === 'unrated' ? false : null, scenes: w.scenes, performers: kind === 'performer' && Object.keys(as).length ? (as as Schemas['PeopleQuery']) : null }
}
/** What was chosen on an earlier visit. */
export function whoWas(kept: string | null): Who { try { const w = JSON.parse(kept ?? '{}'); return { ...everyone(), ...(w && w.base in NAMES ? w : {}) } } catch { return everyone() } }
