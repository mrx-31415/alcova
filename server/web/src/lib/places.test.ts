import { expect, test } from 'vitest'
import { called, marks, row, within } from './places'

const months = [{ name: '2021-03', first: 0 }, { name: '2021-02', first: 40 }, { name: '2020-12', first: 50 }, { name: '2019', first: 90 }, { name: '', first: 95 }]
test('the part something is in', () => {
  expect([0, 39, 40, 94, 95, 400].map(i => within(months, i)?.name)).toEqual(['2021-03', '2021-03', '2021-02', '2019', '', ''])
  expect(within([], 3)).toBeUndefined()
})
test('parts have plain names', () => {
  expect([called('2021-03', 'date'), called('2019', 'date'), called('', 'date'), called('', 'my.rating'), called('80', 'my.rating'), called('600', 'duration'), called('M', 'title')])
    .toEqual(['Mar 2021', '2019', 'No date', 'Not rated', 'Rated 4', '10–20 minutes', 'M'])
})
test('along the line are years, with room between them', () => {
  expect(marks(months, 100, 500, 'date').map(m => m.text)).toEqual(['2021', '2020', '2019', '–'])
  expect(marks(months, 100, 100, 'date').map(m => m.text)).toEqual(['2021', '2020', '2019'])
})
test('a list begins at a whole row', () => { expect([row(0, 4), row(7, 4), row(8, 4), row(-3, 4), row(5, 1)]).toEqual([0, 4, 8, 0, 5]) })
