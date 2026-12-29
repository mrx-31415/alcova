import { expect, test } from 'vitest'
import { last, learns, NONE, pause, short, sorted, told, why, type Result, type Run } from './exam'
const run = (more: Partial<Run> = {}): Run => ({ run: 1, state: 'label', done: 1, total: 9, note: 'ok', ...more })
const result = (more: Partial<Result> = {}): Result => ({ verdict: 'pass', judged: 24, precision: 0.8, low: 0.68, high: 0.92, recall: 0.04, bands: [{ band: 'low', yes: 9, no: 9, unsure: 0 }, { band: 'sure', yes: 21, no: 3, unsure: 1 }], ...more })
test('it goes on until it is ready, stopped or can’t', () => {
  expect([undefined, run(), run({ state: 'ready' }), run({ state: 'blocked' }), run({ state: 'cancelled' })].map(learns)).toEqual([false, true, false, false, false])
  expect([run({ note: 'waiting' }), run(), run({ state: 'fit' })].map(pause)).toEqual([5000, 2000, 2000])
  expect([last([{ run: 2 }, { run: 5 }, { run: 3 }], 'run'), last([], 'run' as never)]).toEqual([{ run: 5 }, undefined])
})
test('why it stopped says what to do, and which answers are missing', () => {
  const a = { yes: 30, no: 4, lookalike: 3, minimum: 20, short: 'no' }
  expect(short(a)).toBe('You said yes to 30 and no to 7 pictures it can learn from. It needs 13 more no.')
  expect(short({ ...a, yes: 1, short: 'yes' })).toContain('needs 19 more yes.')
  expect(short({ yes: 1, no: 2, minimum: 20, short: 'both' })).toContain('needs 19 more yes and 18 more no.')
  expect(why(run({ note: 'answers', answers: a }))).toBe(short(a))
  expect(why(run({ note: 'answers' }))).toContain('more of your answers')
  expect(why(run({ note: 'model' }))).toContain('vision model is off')
  expect(why(run({ note: 'a newer word' }))).toBe('It couldn’t go on.')
})
test('a result says what was right, how certain that is and how much it finds', () => {
  expect(told(result())).toEqual(['Where it was sure, it was right in 21 of 24 pictures.', 'Over all your videos that is about 80%, likely between 68% and 92%. It passes from 80%.', 'It finds about 4% of what is there.'])
  expect(told(result({ recall: 0.001 }))[2]).toBe('It finds less than 1% of what is there.')
  expect(told(result({ verdict: 'unknown', precision: undefined, recall: undefined }))[1]).toContain('Another exam')
  expect(told(result({ sure: 1312, excluded: 1 })).slice(3)).toEqual(['It is sure about 1,312 of the videos set aside for exams.', '1 video was left out, because the vision model couldn’t look at it.'])
  expect(told(result({ excluded: 2 }))[3]).toContain('2 videos were left out')
  expect(told(result({ verdict: 'unknown', bands: [] }))).toEqual(['There was no picture where it was sure.'])
})
test('a round nobody was asked about says why', () => {
  const round = { round: 1, run: 1, state: 'few-sure', done: 0, total: 5 }
  expect(NONE['few-sure'](round)[1]).toContain('sure about only 5.')
  expect(NONE['few-sure']({ ...round, total: 0 })[1]).toContain('sure about none.')
  expect(NONE.short(round)[0]).toContain('enough pictures')
})
test('what someone saw in a comparison is told for each half on its own', () => {
  const cell = (answer: string, evidence: string, n: number) => ({ answer, evidence, n })
  expect(sorted({ groups: [{ part: 'check', pool: 100, studios: 5, cells: [cell('target', 'target', 9), cell('target', 'unsure', 3), cell('peer', 'peer', 2)] }, { part: 'train', pool: 9, studios: 4, cells: [cell('neither', 'neither', 1)] }, { part: 'train', pool: 0, studios: 0, cells: [] }] }, 'Kites', 'Balls'))
    .toEqual(['Taken at random from what it is most sure of: 12 Kites, 2 Balls. What shows it could be seen in 11 of 14.', 'Chosen because they are hard: 1 neither. What shows it could be seen in 0 of 1.'])
})
