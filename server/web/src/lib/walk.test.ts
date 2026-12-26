import { expect, test } from 'vitest'
import { after, counted, left, sum } from './walk.svelte'
const did = (...n: number[]) => n.map(scene => ({ scene, run: 1, refuse: [], refuse_tags: [], moments: 2, tags: scene % 2 }))
test('the next scene is the next one without an answer', () => {
  const ids = [7, 3, 9, 4]
  expect(after({ ids, did: [] }, 7)).toBe(3)
  expect(after({ ids, did: did(3) }, 7)).toBe(9)
  expect(after({ ids, did: did(7, 3) }, 4)).toBe(null)
  expect(after({ ids, did: did(7, 3) }, 4, true)).toBe(9)
  expect(after({ ids, did: did(7, 3, 9) }, 4, true)).toBe(null)
  expect(left({ ids, did: did(7, 3) })).toBe(2)
})
test('what was added is counted in words', () => {
  expect(sum(did(7, 4))).toEqual({ moments: 4, tags: 1 })
  expect([counted(1, 0), counted(1200, 1), counted(0, 2), counted(0, 0)]).toEqual(['1 moment', '1,200 moments and 1 tag', '2 tags', ''])
})
