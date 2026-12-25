import { expect, it } from 'vitest'
import { fitting, none, type Studio, type StudioChoice } from './studio-filter'
const studio = (id: number, more: Partial<Studio> = {}): Studio => ({ id, name: 'Studio ' + id, aliases: [], picture: null, parent: null, scenes: 5, own: 5, below: 0, linked: false, described: false, ...more })
const all = [studio(1, { below: 1, own: 0, linked: true }), studio(2, { parent: 1, aliases: ['Night Quay'], picture: 'x' }), studio(3, { scenes: 1, own: 1, described: true })]
const ids = (c: Partial<StudioChoice>, q?: string) => fitting(all, { ...none(), ...c }, q).map(s => s.id)
it('nothing chosen lets everything through', () => { expect(ids({})).toEqual([1, 2, 3]); expect(ids({ uses: { own: {} } })).toEqual([1, 2, 3]) })
it('what a studio lacks, and where it is', () => {
  const only = (...only: string[]) => ids({ only })
  expect(only('unlinked')).toEqual([2, 3]); expect(only('nopicture')).toEqual([1, 3]); expect(only('nodetails')).toEqual([1, 2]); expect(only('once')).toEqual([3])
  expect(only('top')).toEqual([1, 3]); expect(only('over')).toEqual([1]); expect(only('alias')).toEqual([2]); expect(only('unlinked', 'nodetails')).toEqual([2])
  // One that a later version knew is not a reason to show everything.
  expect(only('gone')).toEqual([])
})
it('its own scenes and those with the studios below are counted apart', () => {
  expect(ids({ uses: { own: { to: 0 } } })).toEqual([1]); expect(ids({ uses: { all: { from: 5 } } })).toEqual([1, 2]); expect(ids({ uses: { own: { from: 1 }, all: { to: 4 } } })).toEqual([3])
})
it('other names are searched too', () => { expect(ids({}, ' QUAY ')).toEqual([2]); expect(ids({}, 'studio 3')).toEqual([3]); expect(ids({ only: ['top'] }, 'quay')).toEqual([]) })
it('those of the scenes that fit, and the studios above them', () => {
  const inside = (...l: number[]) => fitting(all, none(), '', new Set(l)).map(s => s.id)
  expect([inside(2), inside(3), inside(), inside(2, 1)]).toEqual([[1, 2], [3], [], [1, 2]]); expect(fitting(all, { ...none(), only: ['alias'] }, '', new Set([2])).map(s => s.id)).toEqual([2])
})
