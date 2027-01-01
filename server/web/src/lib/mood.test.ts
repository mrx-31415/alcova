import { describe, expect, it } from 'vitest'
import { blank, none, type Chip } from './filter'
import page from '../../index.html?raw'
import { filterOf, iconOf, ICONS, morning, says, simple, toView, viewOf } from './mood'
const chip = (id: number, kind: Chip['kind'] = 'tags', not = false): Chip => ({ kind, id, name: 'n' + id, not })
const ids = (l: Chip[]) => l.map(c => c.id)

describe('a mood', () => {
  it('asks for any one of Only, and for none of Never', () => {
    const v = toView({ only: [chip(1), chip(2), chip(3, 'studio')], never: [chip(4), chip(5, 'performers')] })
    expect(filterOf(v)).toEqual({ all: [
      { not: { field: 'tags', op: 'any', value: [4], children: true } }, { not: { field: 'performers', op: 'any', value: [5], children: false } },
      { any: [{ field: 'tags', op: 'any', value: [1], children: true }, { field: 'tags', op: 'any', value: [2], children: true }, { field: 'studio', op: 'any', value: [3], children: true }] },
    ] })
  })
  it('comes back as the two lists it was made of', () => {
    for (const [only, never] of [[[], []], [[1], []], [[], [4]], [[1, 2], [4, 5]], [[1], [4]]]) {
      const l = simple(toView({ only: only.map(i => chip(i)), never: never.map(i => chip(i)) }))!
      expect([ids(l.only), ids(l.never)]).toEqual([only, never])
    }
    expect(says(toView({ only: [], never: [] }))).toBe(false); expect(says(toView({ only: [chip(1)], never: [] }))).toBe(true)
  })
  it('is no two lists if it says more', () => {
    const more = (f: (s: ReturnType<typeof none>) => void) => { const v = toView({ only: [chip(1), chip(2)], never: [chip(4)] }); f(v.sets[0]); return simple(v) }
    expect(more(() => {})).not.toBeNull()
    expect(more(s => { s.unplayed = true })).toBeNull(); expect(more(s => { s.r.min = ['5', ''] })).toBeNull(); expect(more(s => { s.chips.push(chip(9)) })).toBeNull()
    expect(more(s => { s.chips.push(chip(9, 'folder', true)) })).toBeNull(); expect(more(s => { s.groups![0].not = true })).toBeNull(); expect(more(s => { s.groups![0].mode = undefined })).toBeNull()
    // Both of two tags are needed: Only would mean either.
    const two = blank(); two.sets[0].chips = [chip(1), chip(2)]; expect(simple(two)).toBeNull()
    const sets = blank(); sets.sets = [{ ...none(), chips: [chip(1)] }, { ...none(), chips: [chip(2)] }]; expect(simple(sets)).toBeNull()
  })
  it('made elsewhere stays one piece', () => {
    const filter = { field: 'id', op: 'any', value: [1] }, v = viewOf({ name: 'x', filter })
    expect(simple(v)).toBeNull(); expect(filterOf(v)).toEqual({ all: [filter] })
    const made = toView({ only: [chip(1)], never: [] }); expect(filterOf(viewOf({ name: 'x', filter: {}, editor: { sets: made.sets, cur: 0 } }))).toEqual(filterOf(made))
  })
  it('has an icon that is drawn, or the one for moods', () => {
    for (const icon of Object.keys(ICONS)) { expect(iconOf({ icon })).toBe('mood-' + icon); expect(page).toContain(`id="i-mood-${icon}"`) }
    for (const m of [null, {}, { icon: null }, { icon: 'from elsewhere' }, { icon: 'toString' }]) expect(iconOf(m)).toBe('mood')
  })
  it('is over the next morning, also for one chosen after midnight', () => {
    const at = (h: number, day = 10) => new Date(2027, 0, day, h, 30)
    expect(morning(at(21))).toBe(new Date(2027, 0, 11, 5).getTime() / 1000); expect(morning(at(1))).toBe(new Date(2027, 0, 10, 5).getTime() / 1000); expect(morning(at(5))).toBe(new Date(2027, 0, 11, 5).getTime() / 1000)
  })
})
