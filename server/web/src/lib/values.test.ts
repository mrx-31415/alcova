import { expect, test } from 'vitest'
import { changed, link, numeric, shown, trouble, typed, type Row } from './values'

const row = (was: string, name: string, text: string, old: Row['old'] = null): Row => ({ was, name, text, old })
test('numbers are numbers only when nothing of them would be lost', () => {
  for (const t of ['0', '5', '-5', '1.5', '-0.25', '10', '100']) expect(numeric(t), t).toBe(true)
  for (const t of ['', '007', '1e3', '5 a', '.5', '1.50', '12345678901234567890', '1,5', '+5']) expect(numeric(t), t).toBe(false)
  expect([typed(' 5 ', null, true), typed('5', '4', false), typed('5', 4, false), typed('five', 4, false), typed(' ', 4, false)]).toEqual([5, '5', 5, 'five', null])
  expect([shown(null), shown(1.5), shown('a')]).toEqual(['', '1.5', 'a'])
})
test('only what changed is sent', () => {
  const before = [{ field: 'shelf', value: 4 }, { field: 'code', value: '5' }, { field: 'old', value: '7' }, { field: 'gone', value: 1 }, { field: 'empty', value: null }]
  expect(changed([before[0], before[1], before[4]], [row('shelf', 'shelf', '4', 4), row('code', 'code', '5', '5'), row('empty', 'empty', ''), row('', '', '')])).toEqual({})
  // A renamed text stays text; one emptied goes.
  expect(changed(before, [row('shelf', 'shelf', '6', 4), row('code', 'code', ' ', '5'), row('old', 'new', '7', '7'), row('', 'more', '7')])).toEqual({ shelf: 6, code: null, old: null, new: '7', gone: null, empty: null, more: 7 })
  // The old name given to another.
  expect(changed([{ field: 'a', value: 1 }], [row('a', 'b', '1', 1), row('', 'a', '2')])).toEqual({ a: 2, b: 1 })
})
test('names are there, and once', () => {
  const x = (name: string, was = '') => row(was, name, 'x')
  expect([trouble([x('a'), x('b'), row('', '', '')]), trouble([x('a'), x(' ')]), trouble([x('Shelf', 'Shelf'), x('shelf ')]), trouble([x('a'), x('a')]), trouble([x('Shelf', 'Shelf'), x('shelf', 'shelf')])]).toEqual(['', 'Give every field a name', '“shelf” is there twice', '“a” is there twice', ''])
  expect([link('https://example.org/a'), link('see https://example.org'), link(4)]).toEqual(['https://example.org/a', null, null])
})
