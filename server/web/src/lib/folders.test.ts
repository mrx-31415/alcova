import { expect, test } from 'vitest'
import { named } from './folders'
const f = (id: string, name: string, within: string) => ({ id, name, within, count: 1 }), names = (...all: ReturnType<typeof f>[]) => named(all).map(x => x.name)
test('a folder says where it is only if another has the same name', () => {
  expect(names(f('1', 'videos', ''), f('1/films', 'films', 'videos'), f('1/films/new', 'new', 'videos/films'), f('1/New', 'New', 'videos'))).toEqual(['videos', 'films', 'new in films', 'New in videos'])
  expect(names(f('1/a/films/new', 'new', 'videos/a/films'), f('1/b/films/new', 'new', 'videos/b/films'), f('2', 'new', ''))).toEqual(['new in videos/a/films', 'new in videos/b/films', 'new'])
  expect(named([f('1', 'videos', '')])).toEqual([{ id: '1', name: 'videos', count: 1 }])
})
