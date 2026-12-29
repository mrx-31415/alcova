import { expect, test } from 'vitest'
import { byReason, cantRead, placeOf } from './unreadable'
const file = (id: number, reason: string, folder = '') => ({ id, name: id + '.mp4', folder, library: 'Films', size: 1, reason, said: '', tried_at: 0, trying: false, scene: null }) as Parameters<typeof placeOf>[0]
test('files are listed under what is wrong with them, the most common first', () => {
  expect(byReason([file(1, 'empty'), file(2, 'cut_off'), file(3, 'cut_off')]).map(([r, l]) => [r, l.map(f => f.id)])).toEqual([['cut_off', [2, 3]], ['empty', [1]]])
  expect(byReason([])).toEqual([])
})
test('a place reads from the library inwards', () => { expect([placeOf(file(1, 'empty')), placeOf(file(1, 'empty', 'new/deeper'))]).toEqual(['Films', 'Films / new / deeper']) })
test('one file is one file', () => { expect([cantRead(1), cantRead(2)]).toEqual(['1 file can’t be read', '2 files can’t be read']) })
