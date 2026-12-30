import { expect, it } from 'vitest'
import { PAINTED } from './paintings'
import { KNOBS, full, setting, slim, unpackTunes } from './tune'
import { SCENES } from './planes'
it('has settings for every backdrop with depth, starting at ours', () => {
  expect([...Object.keys(KNOBS), ...PAINTED].sort()).toEqual(Object.keys(SCENES).sort())
  for (const [kind, { amount, shape }] of Object.entries(KNOBS)) {
    expect(full(kind), kind).toEqual({ draw: 0, amount: amount.ours, shape: shape.ours, colour: 1, strength: 100, movement: 100, mirrored: false })
    for (const k of [amount, shape]) { expect(k.ours).toBeGreaterThanOrEqual(k.range[0]); expect(k.ours).toBeLessThanOrEqual(k.range[1]) }
    expect(slim(kind, full(kind)), kind).toEqual({})
  }
})
it('keeps an amount to what suits the backdrop, and only what differs from ours', () => {
  expect(full('spiral', { amount: 50, shape: 300 })).toMatchObject({ amount: 6, shape: 250 })
  expect(full('facets', { amount: 50 }).amount).toBe(50)
  expect(slim('arches', { draw: 4, amount: 8, mirrored: true, colour: undefined })).toEqual({ draw: 4, mirrored: true })
})
it('knows a setting from anything else', () => {
  expect(setting('draw', 12)).toEqual({ ok: { draw: 12 } }); expect(setting('mirrored', false)).toEqual({ ok: { mirrored: false } })
  expect(setting('strength', 400)).toEqual({ needs: 'needs a whole number from 30 to 150' }); expect(setting('draw', 1.5)).toEqual({ needs: 'needs a whole number from 0 to 99999' })
  expect(setting('mirrored', 1)).toEqual({ needs: 'is true or false' }); expect(setting('sparkle', 1)).toBeNull(); expect(setting('toString', 1)).toBeNull()
})
it('keeps the settings of a painting too', () => {
  expect(slim('giza', full('giza', { strength: 80 }))).toEqual({ strength: 80 }); expect(unpackTunes('{"giza":{"strength":80,"mirrored":true}}')).toEqual({ giza: { strength: 80, mirrored: true } })
})
it('reads what is stored, and leaves out what is broken', () => {
  expect(unpackTunes(null)).toEqual({}); expect(unpackTunes('{')).toEqual({}); expect(unpackTunes('7')).toEqual({})
  expect(unpackTunes('{"arches":{"draw":3,"amount":"many","x":1},"swell":5,"other":{"draw":1}}')).toEqual({ arches: { draw: 3 } })
})
