import { expect, test } from 'vitest'
import { at, before, spots, together } from './sparks'
const of = (...l: (number | null)[]) => l.map(seconds => ({ seconds }))

test('sparks close together are one mark with their number, and those without a time have none', () => {
  expect(spots(of(50, 10, null, 11, 13.5), 120)).toEqual([{ seconds: 10, n: 3, who: [] }, { seconds: 50, n: 1, who: [] }])
  // In a long video a mark covers more time, as it is as wide on the screen.
  expect(spots(of(10, 25), 3000)).toEqual([{ seconds: 10, n: 2, who: [] }]); expect(spots([], 0)).toEqual([])
})
test('a mark is known by its earliest spark, and says once who it was for', () => {
  expect(spots([{ seconds: 12, id: 1, performer: 7 }, { seconds: 10, id: 2, performer: null }, { seconds: 13, id: 3, performer: 7 }, { seconds: 14, id: 4, performer: 8 }], 120)).toEqual([{ seconds: 10, n: 4, id: 2, who: [7, 8] }])
})
test('presses in a row are about the same part, until the video is somewhere else', () => {
  expect([together(10, 18), together(18, 10), together(10, 80), together(null, null), together(null, 3)]).toEqual([true, true, false, true, false])
})
test('the nearest mark within reach is found, and plays from a little before', () => {
  const l = [{ seconds: 10 }, { seconds: 14 }]
  expect([at(l, 13, 5), at(l, 30, 5)]).toEqual([l[1], undefined]); expect([before(l[0]), before({ seconds: 1 })]).toEqual([7, 0])
})
