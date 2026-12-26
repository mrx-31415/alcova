import { expect, test } from 'vitest'
import { between, portions } from './stretch'

test('a stretch goes from one to the other, either way around', () => {
  expect(between([7, 3, 9, 1], 3, 1)).toEqual([3, 9, 1])
  expect(between([7, 3, 9, 1], 1, 3)).toEqual([3, 9, 1])
  expect(between([7, 3], 3, 3)).toEqual([3])
})
test('without a first one only the other is meant', () => {
  expect(between([7, 3], null, 3)).toEqual([3])
  expect(between([7, 3], 8, 3)).toEqual([3])
})
test('some of a list from any number, in parts and never past its end', () => {
  expect(portions(1, 40, 1234)).toEqual([{ offset: 0, limit: 40 }])
  expect(portions(81, 40, 1234)).toEqual([{ offset: 80, limit: 40 }])
  expect(portions(1, 1100, 5000)).toEqual([{ offset: 0, limit: 500 }, { offset: 500, limit: 500 }, { offset: 1000, limit: 100 }])
  expect(portions(90, 40, 100)).toEqual([{ offset: 89, limit: 11 }])
  expect(portions(101, 40, 100)).toEqual([])
})
