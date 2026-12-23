import { expect, test } from 'vitest'
import { called, first, next } from './captions'
const c = (language: string | null, note: string | null = null) => ({ file: 'x', language, note })
test('captions are named by what their file says', () => {
  expect([c('en'), c('pt-br', 'forced'), c(null), c(null, 'commentary'), c('toolongtobeone')].map(called)).toEqual(['English', 'Brazilian Portuguese, forced', 'Captions', 'Captions, commentary', 'toolongtobeone'])
})
test('one after another, then none, and the language chosen last comes back', () => {
  expect([next(-1, 2), next(0, 2), next(1, 2)]).toEqual([0, 1, -1])
  expect([first([c(null), c('en')], 'en'), first([c(null), c('en')], ''), first([c('en')], 'de'), first([c('en')], null)]).toEqual([1, 0, -1, -1])
})
