import { expect, test } from 'vitest'
import type { Schemas } from './api'
import { draw, lately, versions } from './speed-history'
const run = (id: number, more: object = {}) => ({ id, version: '1.0.0', disturbed: false, at: id * 100, ...more }) as Schemas['SpeedRunAbout']
const line = (ms: (number | null)[], more: object = {}, changes: Record<number, 'faster' | 'slower'> = {}) => ({ asked: { name: 'Tags', method: 'GET', path: '/tags', ...more }, points: ms.flatMap((v, i) => (v == null ? [] : [{ run: i + 1, ms: v, p95_ms: v, change: changes[i] ? { before_ms: 1, percent: -50, verdict: changes[i] } : null }])) }) as Schemas['SpeedLine']
test('a line goes from run to run, from nothing at the bottom', () => {
  const d = draw(line([10, 5, null, 10]), [1, 2, 3, 4].map(i => run(i)))
  expect(d.line).toBe('M0.00 2.00L33.33 15.00L100.00 2.00'); expect(d.area).toMatch(/^M0.00 28L.*L100.00 28Z$/); expect([d.dots, d.limit]).toEqual([[], null])
})
test('a disturbed run is beside the line, and doesn’t flatten it', () => {
  const d = draw(line([10, 400, 5], {}, { 2: 'faster' }), [run(1), run(2, { disturbed: true }), run(3)])
  expect(d.line).toBe('M0.00 2.00L100.00 15.00'); expect(d.dots).toEqual([{ i: 1, x: 50, y: 2, kind: 'disturbed' }, { i: 2, x: 100, y: 15, kind: 'faster' }])
})
test('one run is a dot, and a limit is drawn when it is near', () => {
  expect(draw(line([10], { limit_ms: 20 }), [run(1)])).toEqual({ line: '', area: '', limit: 2, dots: [{ i: 0, x: 50, y: 15, kind: 'one' }] })
  expect(draw(line([10], { limit_ms: 500 }), [run(1)]).limit).toBeNull(); expect(draw(line([]), []).line).toBe('')
})
test('the last change and new versions are said', () => {
  const runs = [run(1), run(2, { version: '1.1.0' }), run(3, { version: '1.1.0' })]
  expect(lately(line([10, 5, 5], {}, { 1: 'faster' }), runs, at => 'day ' + at)).toBe('−50% faster on day 200, 1.1.0'); expect(lately(line([1]), runs, String)).toBe(''); expect(versions(runs)).toEqual([{ i: 1, version: '1.1.0' }])
})
