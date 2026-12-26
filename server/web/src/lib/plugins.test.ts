import { describe, expect, it } from 'vitest'
import { grid, inWords, isSet, may, more, old, rows, takes, update } from './plugins'
const p = (x: object = {}) => ({ adds: ['moments'], reads: ['scene.video'], store: null, sites: [], gpu: false, ...x })
describe('plugins', () => {
  it('says what a plugin may do', () => {
    expect(may(p({ sites: ['a.example'], gpu: true, store: 2e6 }))).toEqual(['Adds a timeline of what is in a video, and moments from it', 'Reads the video of the scenes it goes through', expect.stringContaining('Keeps up to'), 'Reaches a.example', 'Uses the graphics card'])
    expect(may(p({ adds: ['new-kind'] }))[0]).toBe('Adds new-kind')
  })
  it('says only what is new in a version that asks for more', () => {
    expect(more(p(), p())).toEqual([]); expect(more(p(), null)).toEqual([])
    expect(more(p(), p({ sites: ['a.example'] })), 'reaching nobody any more is nothing new').toEqual([])
    expect(more(p({ gpu: true, sites: ['a.example', 'b.example'] }), p({ sites: ['a.example'] }))).toEqual(['Reaches b.example', 'Uses the graphics card'])
    expect(more(p({ store: 1e6 }), p({ store: 2e6 }))).toEqual([]); expect(more(p({ store: 2e6 }), p({ store: 1e6 }))).toHaveLength(1)
  })
  it('looks again after a day', () => { expect(old({ read_at: null })).toBe(true); expect(old({ read_at: 1000 }, 1000 + 86000)).toBe(false); expect(old({ read_at: 1000 }, 1000 + 87000)).toBe(true) })
  it('finds the newer version of a plugin', () => {
    const s = { file: '', problem: null, sources: [{ address: 'a', name: null, plugins: [{ id: 'x', offer: 'same' }] }, { address: 'b', name: 'B', plugins: [{ id: 'x', offer: 'update', version: '2' }] }] } as never
    expect(update(s, 'x')).toMatchObject({ version: '2', source: 'b', from: 'B' }); expect(update(s, 'y')).toBeNull(); expect(update(null, 'x')).toBeNull()
  })
  it('says what a try measured', () => {
    expect(inWords({ model: 'Large', look_every: '1 second' })).toBe('Model Large, look every 1 second')
    expect([0.2, 45.4, 95, 240, 5000, 9000].map(takes)).toEqual(['1 s', '45 s', '95 s', '4 min', '83 min', '2.5 h'])
    expect(isSet({ model: 'Large', threads: 0 }, { model: 'Large' })).toBe(true); expect(isSet({ model: 'Fast' }, { model: 'Large' })).toBe(false)
    const p = { id: 'x', state: 'on', trial: true, asks: { adds: ['moments'], reads: [], sites: [] } } as never
    expect(rows(p).map(r => r.id)).toContain('x..speed')
  })
  it('puts what was tried in a table', () => {
    const o = (model: string, every: string) => ({ settings: { model, every } }), all = [o('Fast', '10'), o('Fast', '5'), o('Fast', '1'), o('Large', '10'), o('Large', '1')]
    const g = grid(all)!
    expect([g.across, g.down, g.cols, g.rows.map(r => r.name)]).toEqual(['model', 'every', ['Fast', 'Large'], ['10', '5', '1']])
    expect(g.rows[1].cells).toEqual([all[1], null]); expect(g.rows[2].cells).toEqual([all[2], all[4]])
    // With more models than distances it turns round, and one setting is one column.
    expect(grid([o('a', '1'), o('b', '1')])!.across).toBe('every')
    expect(grid([{ settings: { model: 'a' } }, { settings: { model: 'b' } }])).toMatchObject({ across: null, down: 'model', cols: [''] })
    expect([grid([]), grid([{ settings: { a: 1, b: 2, c: 3 } }]), grid([{ settings: { a: 1 } }, { settings: { b: 1 } }])]).toEqual([null, null, null])
  })
})
