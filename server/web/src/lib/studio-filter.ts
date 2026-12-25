import type { Schemas } from './api'
import { open, type Span } from './tag-filter'
/** Which studios the choices on their page let through, worked out from the list the server sent. It has only those this person sees scenes of. */
export type Studio = Pick<Schemas['StudioCard'], 'id' | 'name' | 'aliases' | 'picture' | 'parent' | 'scenes' | 'own' | 'below' | 'linked' | 'described'>
export type Uses = 'own' | 'all'
export type StudioChoice = { only: string[]; uses: Partial<Record<Uses, Span>> }
export const none = (): StudioChoice => ({ only: [], uses: {} })
/** A studio's own scenes, and those with the studios below it. */
export const USES: Record<Uses, [string, (s: Studio) => number]> = { own: ['Its own scenes', s => s.own], all: ['Scenes with those below', s => s.scenes] }
export const ONLY: Record<string, [string, (s: Studio) => boolean]> = {
  unlinked: ['Not linked to a database', s => !s.linked],
  nopicture: ['Without a picture', s => !s.picture],
  nodetails: ['Without a description', s => !s.described],
  once: ['One scene only', s => s.scenes === 1],
  top: ['Only those at the top', s => s.parent == null],
  over: ['With studios below', s => s.below > 0],
  alias: ['With other names', s => s.aliases.length > 0],
}
/** What is typed is looked for in its name and its other names. */
export const said = (s: Studio, q: string) => !q || [s.name, ...s.aliases].some(n => n.toLowerCase().includes(q))
/** These and all that are above them: what is in a studio is in those it belongs to. */
function above(all: Studio[], ids: Set<number>) {
  const up = new Map(all.map(s => [s.id, s.parent])), out = new Set<number>()
  for (const id of ids) for (let i: number | null | undefined = id; i != null && !out.has(i); i = up.get(i)) out.add(i)
  return out
}
/** `inside` are the studios of the scenes that fit, if any were asked for. */
export function fitting<T extends Studio>(all: T[], c: StudioChoice, typed = '', inside: Set<number> | null = null): T[] {
  const q = typed.trim().toLowerCase(), uses = (Object.keys(USES) as Uses[]).filter(k => !open(c.uses[k])), there = inside && above(all, inside)
  return all.filter(s => said(s, q) && (!there || there.has(s.id)) && c.only.every(o => ONLY[o]?.[1](s)) && uses.every(k => { const n = USES[k][1](s), { from, to } = c.uses[k]!; return (from == null || n >= from) && (to == null || n <= to) }))
}
