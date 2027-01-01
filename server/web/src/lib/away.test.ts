import { expect, test } from 'vitest'
import { Problem } from './api'
import { away, next } from './away'
test('a server that is away is not one that says no', () => {
  const p = (status: number, code = 'unknown') => away(new Problem(status, code, '', null))
  expect([p(0, 'offline'), p(502), p(503), p(504), p(500), p(400), p(401), p(0, 'example'), away(new Error('x'))]).toEqual([true, true, true, true, false, false, false, false, false])
})
test('it is asked again for about a minute, quickly at first', () => {
  const all: number[] = []; for (let i = 0, ms; (ms = next(i)) != null; i++) all.push(ms)
  expect(all.slice(0, 4)).toEqual([500, 1000, 2000, 2000]); const s = all.reduce((a, b) => a + b) / 1000; expect(s).toBeGreaterThan(55); expect(s).toBeLessThan(65)
})
