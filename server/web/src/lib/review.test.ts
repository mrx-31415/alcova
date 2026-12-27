import { expect, test } from 'vitest'
import { around, ending, moved, pictures, score, tight, whole, wider } from './review'
test('the pictures begin before a moment and end after it, inside the video', () => {
  expect(around({ seconds: 100, end: 140 }, 600)).toEqual({ from: 88, to: 152 })
  expect(around({ seconds: 100, end: 102 }, 600)).toEqual({ from: 96, to: 106 })
  expect(around({ seconds: 100, end: 500 }, 510)).toEqual({ from: 55, to: 510 })
  expect(around({ seconds: 1 }, null)).toEqual({ from: 0, to: 15 })
  expect(pictures({ from: 10, to: 20 }, 4)).toEqual([{ from: 10, at: 11.3 }, { from: 12.5, at: 13.8 }, { from: 15, at: 16.3 }, { from: 17.5, at: 18.8 }])
})
test('all of a moment plays, and its last seconds show how it ends', () => {
  expect(whole({ seconds: 30, end: 95 }, 600)).toEqual({ from: 30, to: 95 }); expect(whole({ seconds: 30 }, 600)).toEqual({ from: 30, to: 40 }); expect(whole({ seconds: 30 }, 34)).toEqual({ from: 30, to: 34 })
  expect(ending({ seconds: 30, end: 95 })).toBe(92); expect(ending({ seconds: 30, end: 31 })).toBe(30); expect(ending({ seconds: 30 })).toBe(30)
})
test('the lines never cross, and stay in the video', () => {
  const m = { seconds: 20, end: 30 }
  expect(moved(m, 'start', 25.04, 60)).toEqual({ seconds: 25, end: 30 }); expect(moved(m, 'start', 40, 60)).toEqual({ seconds: 29.5, end: 30 }); expect(moved(m, 'start', -3, 60)).toEqual({ seconds: 0, end: 30 })
  expect(moved(m, 'end', 5, 60)).toEqual({ seconds: 20, end: 20.5 }); expect(moved(m, 'end', 99, 60)).toEqual({ seconds: 20, end: 60 }); expect(moved(m, 'end', 99, null).end).toBe(99)
  expect(moved({ seconds: 5 }, 'start', 80, 60)).toEqual({ seconds: 59.5, end: null })
})
test('the pictures widen to a place outside them', () => {
  const s = { from: 100, to: 200 }
  expect(wider(s, 150, 600)).toEqual(s); expect(wider(s, 40, 600)).toEqual({ from: 25, to: 200 }); expect(wider(s, 5, 600).from).toBe(0)
  expect(wider(s, 300, 600)).toEqual({ from: 100, to: 315 }); expect(wider(s, 300, 305).to).toBe(305); expect(wider(s, 300, null).to).toBe(315)
})
test('it says when one can no longer see past a line', () => {
  const s = { from: 10, to: 110 }
  expect(tight(s, { seconds: 30, end: 90 }, 600)).toBe(false); expect(tight(s, { seconds: 12, end: 90 }, 600)).toBe(true); expect(tight(s, { seconds: 30, end: 108 }, 600)).toBe(true)
  expect(tight({ from: 0, to: 110 }, { seconds: 2, end: 108 }, 110)).toBe(false); expect(tight(s, { seconds: 30 }, null)).toBe(false)
})
test('words are counted by how often they were right', () => {
  expect(score([{ name: 'Leap', yes: true }, { name: 'Run', yes: false }, { name: 'Run', yes: true }])).toEqual([{ name: 'Run', yes: 1, of: 2 }, { name: 'Leap', yes: 1, of: 1 }])
})
