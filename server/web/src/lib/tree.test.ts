import { expect, test } from 'vitest'
import type { Schemas } from './api'
import { grow, joined, troubles } from './tree'
const b = (name: string, videos: number, folders: Schemas['ScanBranch'][] = [], unreadable = false): Schemas['ScanBranch'] => ({ name, videos, folders, unreadable, reading: false, more: 0 })
const t = (path: string, tree: Schemas['ScanBranch'], done = true): Schemas['ScanTree'] => ({ path, tree, done, now: '' })
test('every part of the tree stays in the arch, on what it grows from', () => {
  const many = b('', 900, Array.from({ length: 12 }, (_, i) => b(`folder number ${i}`, i * 13, Array.from({ length: i % 8 }, (_, j) => b(`in ${j}`, j)))))
  for (const [w, h, below] of [[470, 642, 122], [560, 212, 66], [358, 212, 66]]) {
    const all = grow([t('/v', many)], w, h, below), r = Math.min(w / 2, h)
    expect(all.length).toBe(1 + 12 + many.folders.reduce((n, f) => n + f.folders.length, 0))
    for (const l of all) {
      expect(l.x > 0 && l.x < w && l.y > 0 && l.y < h).toBe(true)
      if (l.y < r && (l.x < r || l.x > w - r)) expect(Math.hypot(l.x < r ? l.x - r : l.x - (w - r), l.y - r)).toBeLessThan(r)
      if (l.on) expect(all.findIndex(o => o.key === l.on)).toBeLessThan(all.indexOf(l))
    }
  }
})
test('several folders share a trunk, and what is odd is told', () => {
  const two = [t('/v/films', b('', 5, [b('a', 5, [b('x', 0, [], true)]), b('b', 0)])), t('C:\\more', b('', 0))]
  expect(joined(two)).toMatchObject({ videos: 5, folders: [{ name: 'films' }, { name: 'more' }] })
  expect(troubles(two)).toEqual({ bad: [], empty: ['more'] })
  expect(troubles([two[0]])).toEqual({ bad: ['a/x'], empty: ['b'] })
  expect(troubles([t('/gone', b('', 0, [], true))])).toEqual({ bad: ['/gone'], empty: [] })
  expect(grow([], 400, 600, 100)).toEqual([])
})
