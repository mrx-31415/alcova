import { describe, expect, it } from 'vitest'
import { address, at, chosenIn, icon, offers, opens } from './screens'
describe('interactive pages', () => {
  it('keep what was chosen in their address', () => {
    const v = { like: [{ scene: 3, at: 4.5 }], filter: { name: '50% / “new”', filter: { field: 'id', op: 'gt', value: 1 } } }
    const to = address('p', 's', v)
    expect(to.split('/')).toHaveLength(5)
    expect(chosenIn(to.split('/')[4])).toEqual(v)
    expect(address('p', 's')).toBe('#/screen/p/s')
    for (const bad of [undefined, '', '%', 'x', '3', '[1]', 'null']) expect(chosenIn(bad)).toEqual({})
  })
  it('are opened with what an action was pressed on', () => {
    const all = [{ plugin: 'p', id: 's', name: 'S', icon: 'alike' as const, shape: 'explore' as const, offers: [{ name: 'Go', places: ['player' as const], set: 'like' }] }, { plugin: 'q', id: 't', name: 'T', icon: null, shape: 'explore' as const, offers: [] }]
    expect(offers(all, 'moment')).toEqual([]); expect(offers(undefined, 'player')).toEqual([])
    // An icon this app doesn't know yet is a plug, as is none.
    expect([icon('alike'), icon(null), icon('later' as never)]).toEqual(['alike', 'plug', 'plug'])
    const [o] = offers(all, 'player')
    expect(o).toEqual({ name: 'Go', plugin: 'p', screen: 's', set: 'like', icon: 'alike' })
    expect(chosenIn(opens(o, at(7, 1.23456, 9)).split('/')[4])).toEqual({ like: [{ scene: 7, at: 1.235, to: 9 }] })
    expect(at(7, 5, 5)).toEqual({ scene: 7, at: 5 }); expect(at(7, 5, null)).toEqual({ scene: 7, at: 5 })
  })
})
