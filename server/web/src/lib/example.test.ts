import { expect, test } from 'vitest'
import { question, say } from './filter'
import { nearest, steps } from './example'
const it = (name: string, id: number, count: number) => ({ kind: 'tags' as const, id, name, count })
test('an example is made of what some have, never of what all or none have', () => {
  const items = [it('all', 1, 100), it('most', 2, 80), it('some', 3, 45), it('few', 4, 5), it('none', 5, 0)]
  expect(nearest(items, 100, .4)?.name).toBe('some'); expect(nearest(items, 100, .1)?.name).toBe('few'); expect(nearest([items[0], items[4]], 100, .4)).toBeUndefined()
})
test('each step of the example asks for what is said about it', () => {
  const s = steps({ a: it('A', 1, 40), b: it('B', 2, 20), c: it('C', 3, 10), one: 40, two: 20 }, 'date'), asks = (v: typeof s.one) => JSON.stringify(question(v).filter)
  expect(asks(s.two)).toContain('"all"'); expect(asks(s.two)).not.toContain('"any":[{')
  expect(say(s.group.sets[0])).toBe('(A and (B or C))'); expect(s.or.sets.map(x => say(x))).toEqual(['(A and B)', 'C']); expect(asks(s.or)).toMatch(/^{"any":/)
})
