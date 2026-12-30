import { expect, test } from 'vitest'
import { bothOf } from './better'
import type { Schemas } from './api'

test('both pictures are there only once a sharper one was made', () => {
  const one = (more: Partial<Schemas['BetterOne']>) => ({ state: 'small', waits: null, note: null, src: null, original: null, changed: false, ...more }) as Schemas['BetterOne']
  expect(bothOf(null)).toBeNull(); expect(bothOf(one({}))).toBeNull(); expect(bothOf(one({ src: '/x' }))).toBeNull()
  expect(bothOf(one({ state: 'kept', src: '/x', original: 'a' }), true)).toEqual({ before: '/api/v1/pictures/a', after: '/x', old: false, fresh: true })
  expect(bothOf(one({ state: 'ready', src: '/x', original: 'a' }))).toMatchObject({ old: true, fresh: false })
})
