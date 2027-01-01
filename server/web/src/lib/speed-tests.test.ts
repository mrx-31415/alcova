import { expect, test } from 'vitest'
import type { Schemas } from './api'
import { before, fitting, says } from './speed-tests'
test('a recorded kind of request becomes one for a suite, where that is possible', () => {
  expect(fitting('GET /tags')).toEqual({ name: '', method: 'GET', path: '/tags' })
  expect(fitting('GET /scenes/{id}')!.path).toBe('/scenes/{scene}')
  expect(fitting('GET /scenes/{id}/frame')!.path).toBe('/scenes/{scene}/frame?at=5')
  expect(fitting('GET /pictures/{hash}')!.path).toBe('/pictures/{picture}?w=480')
  expect(fitting('POST /plugins/made-up/api/list')).toEqual({ name: '', method: 'POST', path: '/plugins/made-up/api/list', body: {} })
  for (const no of ['PATCH /me', 'POST /scenes/query', 'GET /collections/{id}', 'GET /performers/{id}/clip/{hash}', 'POST /plugins/{id}/start']) expect(fitting(no), no).toBeNull()
})
test('a difference is said in words', () => {
  const c = (percent: number, verdict: 'faster' | 'slower' | 'same' | 'unsure') => says({ before_ms: 1, percent, verdict })
  expect([c(-52.4, 'faster'), c(7.25, 'slower'), c(3, 'same'), c(90, 'unsure'), says(null)]).toEqual(['−52% faster', '+7.3% slower', 'about the same', 'can’t tell', ''])
})
test('a run is compared with the last one like it', () => {
  const run = (id: number, suite = 1, optimized = true) => ({ id, suite, optimized }) as Schemas['SpeedRunAbout'], all = [run(6), run(5, 2), run(4, 1, false), run(3), run(2)]
  expect([before(all[0], all)?.id, before(all[3], all)?.id, before(all[4], all), before(all[1], all)]).toEqual([3, 2, undefined, undefined])
})
