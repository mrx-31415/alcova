import { describe, expect, it } from 'vitest'
import { inWords, isSet, may, more, old, rows, takes, update } from './plugins'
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
    expect([0.2, 45.4, 89, 120, 5000, 9000].map(takes)).toEqual(['1 s', '45 s', '89 s', '2 min', '83 min', '2.5 h'])
    expect(isSet({ model: 'Large', threads: 0 }, { model: 'Large' })).toBe(true); expect(isSet({ model: 'Fast' }, { model: 'Large' })).toBe(false)
    const p = { id: 'x', state: 'on', trial: true, asks: { adds: ['moments'], reads: [], sites: [] } } as never
    expect(rows(p).map(r => r.id)).toContain('x..speed')
  })
})
