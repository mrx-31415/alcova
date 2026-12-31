import { expect, test } from 'vitest'
import { closed, opened, ROUND, scored, tier } from './quick'
test('fast picks in a row are worth more, and a slow one ends the row', () => {
  let r = opened(1000, 300); expect(r.ends).toBe(1000 + ROUND)
  r = scored(r, 0, 'left'); expect([r.score, r.combo]).toEqual([150, 1])
  r = scored(scored(r, 4000, 'right'), 2000, 'left'); expect([r.score, r.combo, r.gained]).toEqual([150 + 100 + 250, 3, 250]); expect(tier(r.combo).name).toBe('Hot')
  const slow = scored(r, 9000, 'left'); expect([slow.combo, slow.gained, slow.best]).toEqual([0, 100, 3])
  expect(scored(r, 4000, 'tie')).toMatchObject({ combo: 0, gained: 50, answers: 4 }); expect(scored(r, 100, 'later')).toMatchObject({ combo: 0, gained: 0, answers: 3, score: r.score })
  expect(closed(r)).toMatchObject({ done: true, record: true }); expect(closed({ ...r, high: 9999 }).record).toBe(false)
})
