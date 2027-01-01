import { expect, test } from 'vitest'
import type { Schemas } from './api'
import { everything, lay, short, sorted, timeline } from './flame'
const took = (total_ms: number) => ({ count: 1, median_ms: 1, p95_ms: 1, worst_ms: 1, total_ms })
const request = (request: string, all: number, parts: Partial<Record<'waited' | 'database' | 'outside' | 'own', number>>, queries: [string, number][] = []): Schemas['RequestTook'] => ({
  request, given_up: 0, ...took(all), waited: took(parts.waited ?? 0), database: took(parts.database ?? 0), outside: took(parts.outside ?? 0), own: took(parts.own ?? 0), sending: took(0), bytes: 0,
  queries: queries.map(([sql, total_ms]) => ({ sql, count: 2, total_ms, worst_ms: 1 })) })
test('times are short', () => { expect([0.04, 9.94, 10, 999, 1000, 59_000, 552_000].map(short)).toEqual(['0.0 ms', '9.9 ms', '10 ms', '999 ms', '1.0 s', '59.0 s', '9.2 min']) })
test('everything is its kinds of requests, what each was busy with, and the questions', () => {
  const f = everything([request('GET /a', 100, { database: 60, own: 20 }, [['SELECT 1', 50]]), request('POST /plugins/x/api/y', 300, { outside: 290, own: 10 }), request('GET /scenes/{id}/frame', 10, { outside: 10 })])
  expect([f.ms, f.count]).toEqual([410, 3])
  expect(f.children.map(c => c.name)).toEqual(['POST /plugins/x/api/y', 'GET /a', 'GET /scenes/{id}/frame'])
  expect(f.children[0].children.map(c => [c.kind, c.ms])).toEqual([['plugin', 290], ['work', 10]])
  expect(f.children[1].children.map(c => [c.kind, c.ms])).toEqual([['database', 60], ['work', 20], ['rest', 20]])
  expect(f.children[1].children[0].children[0].name).toBe('SELECT 1')
  expect(f.children[2].children[0].kind).toBe('frame')
})
test('parts are never more than the whole', () => {
  const [a] = everything([request('GET /a', 100, { waited: 100, database: 100 }, [['SELECT 1', 300], ['SELECT 2', 100]])]).children
  expect(a.children.reduce((n, c) => n + c.ms, 0)).toBeCloseTo(100)
  const d = a.children.find(c => c.kind === 'database')!
  expect(d.children.map(c => c.ms)).toEqual([37.5, 12.5])
})
test('a tree is laid out from the left, and closer at one of its parts', () => {
  const f = everything([request('GET /a', 300, { own: 300 }), request('GET /b', 100, { own: 50, waited: 50 }), request('GET /c', 0.1, { own: 0.1 })])
  const all = lay(f)
  expect(all.find(b => b.name === 'GET /b')).toMatchObject({ depth: 1, path: ['GET /b'] })
  expect(all.find(b => b.name === 'GET /b')!.left).toBeCloseTo(0.75, 2)
  expect(all.some(b => b.name === 'GET /c')).toBe(false)
  const near = lay(f, ['GET /b'])
  expect(near.map(b => [b.name, b.left, b.width, b.depth])).toEqual([['Everything', 0, 1, 0], ['GET /b', 0, 1, 1], ['Waiting', 0, 0.5, 2], ['Alcova itself', 0.5, 0.5, 2]])
  expect(lay(f, ['gone'])).toEqual(all)
  expect(lay(everything([]))).toHaveLength(1)
})
test('one request goes from left to right, with what is inside below', () => {
  const t = timeline({ request: 'GET /a', ms: 100, spans: [{ part: 'work', from_ms: 0, ms: 50 }, { part: 'database', from_ms: 10, ms: 10, sql: 'SELECT 1' }, { part: 'database', from_ms: 30, ms: 10, sql: 'SELECT 2' }, { part: 'plugin', from_ms: 50, ms: 60 }] })
  expect(t.map(b => [b.name, b.depth])).toEqual([['GET /a', 0], ['Alcova itself', 1], ['SELECT 1', 2], ['SELECT 2', 2], ['Plugin', 1]])
  expect(t[2]).toMatchObject({ left: 0.1, width: 0.1 })
  expect(t[4].left + t[4].width).toBe(1)
})
test('rows are sorted by words or numbers, either way', () => {
  const rows = [{ n: 2, t: 'b' }, { n: 1, t: 'c' }, { n: 2, t: 'a' }]
  expect(sorted(rows, r => r.n, true).map(r => r.t)).toEqual(['b', 'a', 'c'])
  expect(sorted(rows, r => r.t, false).map(r => r.t)).toEqual(['a', 'b', 'c'])
})
