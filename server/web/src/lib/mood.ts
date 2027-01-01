/** A mood as its editor shows it: two lists, or anything the filter panel can say. */
import { blank, filled, none, parts, question, type Chip, type Choice, type Kind, type Node, type View } from './filter'

export const KINDS = ['tags', 'performers', 'studio'] as const satisfies readonly Kind[]
/** What a mood can have instead of the icon for moods. None says much about what is in it, as whoever watches along sees it too.
 *  The TV app has its own copy of the drawings, in MoodIcons.kt. */
export const ICONS: Record<string, string> = { sun: 'Sun', flame: 'Flame', candle: 'Candle', leaf: 'Leaf', wave: 'Waves', cloud: 'Cloud', rain: 'Rain', mountain: 'Mountain', feather: 'Feather', flower: 'Flower', wine: 'Wine glass', coffee: 'Cup', sofa: 'Sofa', two: 'Two people', heart: 'Heart', star: 'Star', sparkles: 'Sparkles', bolt: 'Bolt', crown: 'Crown', diamond: 'Diamond', note: 'Music', mask: 'Mask', dice: 'Dice', clock: 'Clock' }
/** One from a newer or another app may not be here. */
export const iconOf = (m: { icon?: string | null } | null | undefined) => m?.icon && Object.hasOwn(ICONS, m.icon) ? 'mood-' + m.icon : 'mood'
export type Simple = { /** Any one of these is enough */ only: Chip[]; never: Chip[] }
const known = (c: Chip) => (KINDS as readonly string[]).includes(c.kind)
const bare = (s: Choice) => !s.saved && !s.conds?.length && !Object.values(s.r).some(r => r?.some(v => v !== '')) && !s.height && !s.unplayed && !s.fav && !s.not && !s.off

/** The two lists as a filter, the way the panel would make it. */
export function toView({ only, never }: Simple): View {
  const v = blank(), set = v.sets[0]
  set.chips = never.map(c => ({ ...c, not: true }))
  if (only.length === 1) set.chips.unshift({ ...only[0], not: false })
  else if (only.length) set.groups = [{ ...none(), id: 1, mode: 'any', chips: only.map(c => ({ ...c, not: false })) }]
  return v
}
/** The two lists, if that is all a filter says. */
export function simple(v: View): Simple | null {
  const sets = v.sets.filter(s => parts(s).length)
  if (!sets.length) return { only: [], never: [] }
  const [s] = sets, groups = (s.groups ?? []).filter(filled), here = s.chips.filter(c => !c.not)
  if (sets.length > 1 || groups.length > 1 || !bare(s) || !s.chips.every(known) || here.length + groups.length > 1) return null
  const [g] = groups
  if (g && !(g.mode === 'any' && bare(g) && !g.groups?.length && g.chips.every(c => known(c) && !c.not))) return null
  return { only: g?.chips ?? here, never: s.chips.filter(c => c.not) }
}
export const says = (v: View) => v.sets.some(filled)
export const filterOf = (v: View) => question(v).filter as Node | null
/** A mood made elsewhere has no choices to show, so its filter stays one piece. */
export function viewOf(m: { name: string; filter: unknown; editor?: unknown }): View {
  const e = m.editor as View | null | undefined
  if (e && Array.isArray(e.sets) && e.sets.length && e.sets[e.cur]) return { ...blank(), sets: structuredClone(e.sets), cur: e.cur }
  const v = blank()
  v.sets[0].saved = { name: m.name, filter: m.filter as Node }
  return v
}
/** When a mood that was chosen now is over: the next morning at five, as an evening often goes on past midnight. In Unix seconds. */
export function morning(now = new Date()): number {
  const d = new Date(now)
  if (d.getHours() >= 5) d.setDate(d.getDate() + 1)
  d.setHours(5, 0, 0, 0)
  return Math.floor(d.getTime() / 1000)
}
