import { describe, expect, it, test } from 'vitest'
import { called, find, input, inPart, look, lost, make, own, partOf, ready, search, step, taken, tests, unit, untested, ways, word, type Field } from './conditions'

const f = (field: string, kind: string, ops: string[]): Field => ({ field, label: field + ' label', kind, ops, sortable: true })
const NUM = ['eq', 'gt', 'gte', 'lt', 'lte', 'between', 'is_null']
const FIELDS = [f('title', 'text', ['contains', 'eq', 'is_null']), f('duration', 'number', NUM), f('size', 'number', NUM), f('date', 'date', NUM),
  f('created_at', 'time', NUM), f('cover', 'picture', ['is_null']), f('organized', 'yesno', NUM), f('services', 'choice', ['any', 'is_null']),
  f('tags', 'tags', ['any', 'is_null']), f('path', 'text', ['contains', 'eq']), f('mystery', 'number', ['eq']), f('video_codec', 'choice', ['any', 'is_null']), f('frame_rate', 'number', NUM), f('bit_rate', 'number', NUM)]
const by = (name: string) => FIELDS.find(x => x.field === name)!
const way = (name: string, label: string) => ways(by(name)).find(w => w.label === label)!

describe('finding a field', () => {
  it('groups what fits every word, and leaves out what has a list of its own', () => {
    expect(find(FIELDS, '').map(([g, l]) => [g, l.map(x => x.field)])).toEqual([
      ['The scene', ['title', 'date', 'created_at', 'cover', 'organized']], ['The file', ['duration', 'size', 'path', 'video_codec', 'frame_rate', 'bit_rate']], ['Links', ['services']], ['Other', ['mystery']]])
    expect(find(FIELDS, 'Length')[0][1].map(x => x.field)).toEqual(['duration'])
    expect(find(FIELDS, 'stashdb')[0][1].map(x => x.field)).toEqual(['services'])
    expect(find(FIELDS, 'file big')[0][1].map(x => x.field)).toEqual(['size'])
    expect(find(FIELDS, 'nothing like it')).toEqual([])
  })
  it('names a field it doesn’t know by what the server calls it', () => {
    expect(look(by('mystery'))).toEqual({ name: 'mystery label', group: 'Other' })
    expect([unit(by('mystery')), step(by('mystery')), unit(by('size')), step(by('size'))]).toEqual(['', 1, 'GB', 0.1])
  })
})

describe('ways to compare', () => {
  it('keeps cover size presets and the two picture states editable', () => {
    const cover = f('cover_size', 'number', [...NUM, 'is_unknown', 'is_missing'])
    for (const [label, op, value] of [
      ['smaller than 700 px', 'lt', 700], ['at most 480 px', 'lte', 480],
      ['unknown size', 'is_unknown', undefined], ['no cover', 'is_missing', undefined],
    ]) {
      const options = ways(cover), choice = options.find(w => w.label === label)!
      const c = make(cover, choice, [])
      expect(c).toMatchObject({ field: 'cover_size', op, text: `Cover size: ${label}` })
      expect(c.value).toBe(value)
      expect(taken(cover, c)).toEqual({ way: options.indexOf(choice), values: [] })
    }
  })
  it('offers only what the server can answer', () => {
    expect(ways(by('path')).map(w => w.label)).toEqual(['contains', 'is exactly'])
    expect(ways(by('mystery')).map(w => w.label)).toEqual(['exactly'])
    expect(ways(by('title')).map(w => w.label)).toEqual(['contains', 'is exactly', 'is empty', 'is not empty'])
    expect(ways(by('date')).map(w => w.label)).toEqual(['on or after', 'on or before', 'between', 'on', 'is not known', 'is known'])
    expect(ways(by('organized')).map(w => w.label)).toEqual(['yes', 'no'])
    expect(ways(by('cover')).map(w => w.label)).toEqual(['is there', 'is missing'])
    expect(ways(by('services')).map(w => w.label)).toEqual(['yes', 'no', 'to', 'not to'])
    expect([input(by('date')), input(by('created_at')), input(by('title')), input(by('size'))]).toEqual(['date', 'date', 'text', 'number'])
  })
  it('tells half typed from ready', () => {
    expect(ready(by('duration'), way('duration', 'at least'), [''])).toBe(false)
    expect(ready(by('duration'), way('duration', 'at least'), ['x'])).toBe(false)
    expect(ready(by('duration'), way('duration', 'at least'), ['20'])).toBe(true)
    expect(ready(by('duration'), way('duration', 'at least'), [20])).toBe(true)
    expect(ready(by('duration'), way('duration', 'at least'), [null])).toBe(false)
    expect(ready(by('duration'), way('duration', 'between'), ['20'])).toBe(false)
    expect(ready(by('date'), way('date', 'on'), ['2024-5'])).toBe(false)
    expect(ready(by('date'), way('date', 'on'), ['2024-05-01'])).toBe(true)
    expect(ready(by('title'), way('title', 'contains'), ['  '])).toBe(false)
    expect(ready(by('title'), way('title', 'contains'), ['rain'])).toBe(true)
    expect(ready(by('cover'), way('cover', 'is missing'), [])).toBe(true)
  })
})

describe('the condition', () => {
  it('counts in the server’s units and says it in people’s', () => {
    expect(make(by('duration'), way('duration', 'at most'), [50])).toEqual({ field: 'duration', op: 'lte', value: 3000, text: 'Length at most 50 min' })
    expect(make(by('duration'), way('duration', 'at least'), ['20'])).toEqual({ field: 'duration', op: 'gte', value: 1200, text: 'Length at least 20 min' })
    expect(make(by('size'), way('size', 'between'), ['1', '2'])).toEqual({ field: 'size', op: 'between', value: [1024 ** 3, 2 * 1024 ** 3], text: 'File size 1 to 2 GB' })
    expect(make(by('mystery'), way('mystery', 'exactly'), ['5'])).toEqual({ field: 'mystery', op: 'eq', value: 5, text: 'mystery label exactly 5' })
    expect(make(by('title'), way('title', 'contains'), [' rain '])).toEqual({ field: 'title', op: 'contains', value: 'rain', text: 'Title contains “rain”' })
    expect(make(by('date'), way('date', 'on or before'), ['2024-05-01'])).toEqual({ field: 'date', op: 'lte', value: '2024-05-01', text: 'Release date on or before 2024-05-01' })
  })
  it('needs no value for yes, no, there and missing', () => {
    expect(make(by('cover'), way('cover', 'is there'), [])).toEqual({ field: 'cover', op: 'is_null', text: 'Cover is there', invert: true })
    expect(make(by('organized'), way('organized', 'no'), [])).toEqual({ field: 'organized', op: 'eq', value: false, text: 'Organized: no' })
    expect(make(by('services'), way('services', 'to'), ['https://stashdb.org/graphql', 'https://box.example:9/graphql'])).toEqual({ field: 'services', op: 'any', value: ['https://stashdb.org/graphql', 'https://box.example:9/graphql'], text: 'Linked to StashDB or box.example:9' })
    expect(make(by('services'), way('services', 'not to'), ['https://stashdb.org/graphql'])).toMatchObject({ invert: true, text: 'Not linked to StashDB' })
    expect(make(by('services'), way('services', 'no'), [])).toEqual({ field: 'services', op: 'is_null', text: 'Linked to a service: no' })
  })
  it('takes in the whole of the last day of a time', () => {
    const start = new Date('2024-05-01T00:00:00').getTime() / 1000
    expect(make(by('created_at'), way('created_at', 'on or before'), ['2024-05-01']).value).toBe(start + 86399)
    expect(make(by('created_at'), way('created_at', 'on or after'), ['2024-05-01']).value).toBe(start)
    expect(make(by('created_at'), way('created_at', 'on'), ['2024-05-01'])).toEqual({ field: 'created_at', op: 'between', value: [start, start + 86399], text: 'Added on 2024-05-01' })
  })
  it('is exactly what people round it to, but nothing is nothing', () => {
    const at = (f: string, t: string) => make(by(f), way(f, 'exactly'), [t])
    const film = at('frame_rate', '23.976'), [a, b] = film.value as [number, number]
    expect([film.op, film.text, a < 24000 / 1001 && 24000 / 1001 < b, b < 24]).toEqual(['between', 'Frame rate exactly 23.976 fps', true, true])
    expect(at('bit_rate', '5')).toMatchObject({ op: 'between', value: [4.95e6, 5.05e6], text: 'Bitrate exactly 5 Mbit/s' })
    expect(at('bit_rate', '0')).toEqual({ field: 'bit_rate', op: 'eq', value: 0, text: 'Bitrate exactly 0 Mbit/s' })
  })
  it('is one or more of a short list, or not known', () => {
    const f = by('video_codec'), is = way('video_codec', 'is')
    expect([ready(f, is, []), ready(f, is, ['av1']), ready(f, way('video_codec', 'is not known'), [])]).toEqual([false, true, true])
    expect(make(f, is, ['hevc', 'av1'])).toEqual({ field: 'video_codec', op: 'any', value: ['hevc', 'av1'], text: 'Video codec is HEVC (H.265) or AV1' })
    expect(make(f, way('video_codec', 'is not'), ['h264'])).toEqual({ field: 'video_codec', op: 'any', value: ['h264'], text: 'Video codec is not H.264', invert: true })
    expect(make(f, way('video_codec', 'is not known'), [])).toEqual({ field: 'video_codec', op: 'is_null', text: 'Video codec is not known' })
    expect(word('odd')).toBe('ODD')
  })
})

describe('changing a condition', () => {
  it('gives back what was chosen and typed, for every field and way', () => {
    const typed: Record<string, string[]> = { number: ['29.97', '60.5'], text: ['sea side', ''], date: ['2020-02-03', '2021-11-30'] }
    for (const f of FIELDS) for (const [i, w] of ways(f).entries()) {
      const values = !w.needs ? [] : f.kind === 'choice' ? ['h264', 'hevc'] : typed[input(f)].slice(0, w.needs)
      expect([f.field, w.label, taken(f, make(f, w, values))]).toEqual([f.field, w.label, { way: i, values }])
    }
  })
  it('says never opened of time watched, as that is not the same as none', () => {
    const f: Field = { field: 'my.watched', label: '', kind: 'number', sortable: true, ops: ['eq', 'gte', 'lte', 'between', 'is_null'] }, way = (label: string) => ways(f).find(w => w.label === label)!
    expect(make(f, way('never opened'), [])).toEqual({ field: 'my.watched', op: 'is_null', text: 'Time watched: never opened' })
    expect(make(f, way('at least'), ['5'])).toEqual({ field: 'my.watched', op: 'gte', value: 300, text: 'Time watched at least 5 min' })
  })
  it('asks how far looking up got at each site', () => {
    const at = (field: string, label: string): Field => ({ field, label, kind: 'lookup', sortable: false, ops: ['any'] }), one = at('lookup:https://stashdb.org/graphql', 'StashDB'), any = at('lookup', 'Looked up')
    expect(ways(one).map(w => w.label)).toEqual(['a match is waiting', 'nothing found', 'no lookup known', 'linked']); expect(ways(any).map(w => w.label)).toEqual(['a match is waiting', 'nothing found', 'no lookup known'])
    const c = make(one, ways(one)[1], []); expect(c).toEqual({ field: one.field, op: 'any', value: ['nothing'], text: 'On StashDB: nothing found' })
    expect(taken(one, c)).toEqual({ way: 1, values: [] }); expect(find([one, any], 'stashdb')).toEqual([['Links', [one, any]]])
  })
  it('knows nothing of one that was put another way', () => {
    expect(taken(by('duration'), { field: 'duration', op: 'gte', value: 60, text: 'Long ones' })).toBeNull(); expect(taken(by('cover'), { field: 'cover', op: 'eq', text: 'Cover' })).toBeNull()
  })
})

describe('custom fields', () => {
  it('are asked about by what they hold', () => {
    expect(ways(own('shelf', true)).map(w => w.label)).toEqual(['at least', 'at most', 'between', 'exactly', 'is empty', 'is not empty'])
    expect(ways(own('lent to', false)).map(w => w.label)).toEqual(['contains', 'is exactly', 'is empty', 'is not empty'])
    expect(find([own('rack', false, 'Attic shelf')], 'attic').length + find([own('rack', false, 'Attic shelf')], 'rack').length).toBe(2)
    expect(find([own('Lent to', false)], 'lent')).toEqual([['Custom fields', [own('Lent to', false)]]])
  })
  it('take any number, where other numbers go up one by one', () => {
    expect(step(own('shelf', true))).toBe('any'); expect(step({ ...own('shelf', true), field: 'performer_count' })).toBe(1)
  })
  it('go to the list of performers and come back the same', () => {
    const made = [own('fans', true), own('agent', false)].flatMap(x => ways(x).map(w => make(x, w, x.kind === 'number' ? ['5', '9.5'] : ['Birch'])))
    expect(tests(made).map(untested)).toEqual(made)
    expect(tests([{ ...made[0], not: true }, { ...made[1], off: true }])).toEqual([{ field: 'fans', op: 'gte', value: 5, not: true }])
    expect(untested({ field: 'fans', op: 'gte', value: 5, not: true })).toEqual({ ...made[0], not: true })
    for (const bad of [{ field: 'x', op: 'near', value: 1 }, { field: 'x', op: 'between', value: 1 }, { field: 'x', op: 'gte' }]) expect(untested(bad)).toBeNull()
  })
  it('can still be changed when nothing has them any more', () => {
    const c = make(own('shelf', true), ways(own('shelf', true))[0], ['4'])
    expect(taken(lost(c)!, c)).toEqual({ way: 0, values: ['4'] }); expect(lost({ field: 'title', op: 'eq', value: 'x', text: '' })).toBeUndefined()
  })
})

test('fields are in parts, the common ones first, and a few more are not hidden', () => {
  const f = (field: string, kind = 'number') => ({ field, label: field, kind, ops: ['eq'], sortable: false })
  expect(['title', 'services', 'size', 'my.sparks', 'other'].map(n => partOf(f(n)))).toEqual(['Scene', 'Scene', 'Video', 'Watched and rated', 'Other'])
  const video = [f('width'), f('path'), f('size'), f('frame_rate'), f('duration'), f('tags', 'tags')]
  expect(inPart(video, 'Video').rows.map(x => x.field)).toEqual(['duration', 'size', 'width', 'path', 'frame_rate']); expect(inPart(video, 'Video').few).toBe(2)
  expect(inPart(video.slice(0, 3), 'Video').few).toBe(3); expect(inPart([f('x'), f('y'), f('z')], 'Other').few).toBe(3)
})
test('the name of a part finds what is in it, after what fits by itself', () => {
  const f = (field: string) => ({ field, label: field, kind: 'number', ops: ['eq'], sortable: false }), l = [f('size'), f('my.sparks'), f('my.plays'), f('performer_count'), f('video_codec')]
  expect(search(l, 'watched').map(x => x.field)).toEqual(['my.plays', 'my.sparks']); expect(search(l, 'performers').map(x => x.field)).toEqual(['performer_count']); expect(search(l, 'video').map(x => x.field)).toEqual(['video_codec', 'size'])
  expect([called('Tags of performers', 'perf'), called('Tags', 'ta'), called('Studios', 'dios')]).toEqual([true, false, false])
})
