import { expect, test } from 'vitest'
import { came, looks, unseen, why, type Find } from './suggest'

const counts = { open: 2, later: 0, added: 0, rejected: 0 }, find = (more: Partial<Find>): Find => ({ find: 1, state: 'ready', done: 1, total: 1, note: 'ok', counts, ...more })
test('it says why it can’t look for scenes', () => {
  expect(why({ why: 'ok' })).toBe(''); expect(why({ find: find({}) })).toBe('')
  expect(why({ why: 'exam' })).toContain('pass an exam first'); expect(why({ why: 'something new' })).toContain('can’t look')
  expect(why({ find: find({ state: 'blocked', note: 'model' }) })).toContain('vision model'); expect(why({ find: find({ state: 'blocked', note: 'ok' }) })).toContain('couldn’t go on')
})
test('it looks until it is done or was stopped', () => {
  expect([find({ state: 'rank' }), find({ state: 'check' }), find({}), find({ state: 'cancelled' }), null].map(looks)).toEqual([true, true, false, false, false])
})
test('it says what came of it', () => {
  expect(came(counts)).toBe(''); expect(came({ open: 0, later: 1, added: 1200, rejected: 3, gone: 2 })).toBe('1,200 added, 3 rejected, 1 for later, 2 not needed any more')
})
test('what is on the page already doesn’t come twice', () => { const i = (item: number) => ({ item, revision: 0, scene: item, at: 1 }); expect(unseen([i(1), i(2), i(3)], [1, 3]).map(x => x.item)).toEqual([2]) })
