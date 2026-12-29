import { expect, it } from 'vitest'
import type { Schemas } from './api'
import { compareList, compareText, matchChanges, personDetails, sceneDetails } from './find-details'

it('compares text ignoring case and whitespace and checks only empty fields', () => {
  expect(compareText('title', 'Title', ' The  Ferry ', 'the ferry')).toEqual([])
  expect(compareText('date', 'Released', '2020', '   ')).toEqual([])
  const fields = [
    ...compareText('title', 'Title', 'My ferry', 'The ferry'),
    ...compareText('date', 'Released', '  ', '2023-04-05'),
    ...compareText('height_cm', 'Height', null, 171),
  ]
  expect(matchChanges(fields, fields.map(f => f.theirs.map(x => x.checked)))).toEqual({ date: '2023-04-05', height_cm: 171 })
})

it('adds only selected list entries while preserving existing ones', () => {
  const fields = compareList('tags', 'Tags', [{ label: 'Sand  Dunes', value: 1 }], [
    { label: 'Dunes', value: 1 }, { label: ' sand dunes ', value: { found: 'dunes' } },
    { label: 'Sea', value: 2 }, { label: 'Gulls', value: { found: 'gulls' } },
  ])
  expect(fields[0].theirs.map(x => [x.label, x.checked])).toEqual([['Sea', false], ['Gulls', false]])
  expect(matchChanges(fields, [[false, true]])).toEqual({ tags: [1, { found: 'gulls' }] })
})

it('keeps a performer’s name and takes a selected photo in the same patch as their fields', () => {
  const p = { name: 'Dora Vale', aliases: [], links: [], picture: 'old', gender: 'Female' } as unknown as Schemas['Performer']
  const m: Schemas['PersonMatch'] = { id: 8, service: 'https://box.example/graphql', service_name: 'Box', linked: false, has_picture: true, pictures: [],
    found: { id: 'dora', name: ' dora  vale ', aliases: ['D. Vale'], links: [], merged: [], gender: 'female', eye_color: 'Green' } }
  const fields = personDetails(p, m)
  expect(fields.map(f => [f.key, f.theirs[0].checked])).toEqual([['eye_color', true], ['aliases', true], ['photo_from_match', false]])
  expect(matchChanges(fields, [[true], [false], [true]])).toEqual({ eye_color: 'Green', photo_from_match: true })
  expect(personDetails({ ...p, eye_color: ' green ', aliases: ['D. Vale'] }, { ...m, has_picture: false })).toEqual([])
})

it('offers every picture of a match, of which one can be taken', () => {
  const s = { title: 'Morning Ferry', cast: [], tags: [], links: [], cover: 'old' } as unknown as Schemas['Scene']
  const m = { id: 9, title: 'Morning Ferry', has_picture: true, pictures: [{ id: 'aa', width: 1600, height: 900 }, { id: 'bb', width: 0, height: 0 }], more: { tags: [], links: [] }, performers: [] } as unknown as Schemas['Candidate']
  const fields = sceneDetails(s, m)
  expect(fields).toMatchObject([{ key: 'cover_from_match', theirs: [
    { label: '/api/v1/matches/9/picture?image=aa', size: '1600 × 900 px', group: 'picture', checked: false }, { label: '/api/v1/matches/9/picture?image=bb', size: undefined, group: 'picture' }] }])
  expect(matchChanges(fields, [[false, true]])).toEqual({ cover_from_match: true, match_picture: 'bb' })
  expect(matchChanges(fields, [[false, false]])).toEqual({})
})

it('confirms a tag merge only when its proposed name is selected', () => {
  const [name] = compareText('name', 'Name', 'Waterfront', 'Beach')
  const fields = [{ ...name, mergeInto: 2 }, ...compareText('details', 'Description', null, 'Where the sand meets the water.')]
  expect(matchChanges(fields, [[false], [true]])).toEqual({ details: 'Where the sand meets the water.' })
  expect(matchChanges(fields, [[true], [true]])).toEqual({ name: 'Beach', merge_into: 2, details: 'Where the sand meets the water.' })
})

it('ignores a scene’s filename fallback and leaves the cover opt-in even when empty', () => {
  const s = { title: 'The Ferry', file: { path: '/made-up/The Ferry.mp4' }, cast: [], tags: [], links: [] } as unknown as Schemas['Scene']
  const m = { id: 9, title: 'Morning Ferry', has_picture: true, pictures: [], more: { tags: [], links: [] }, performers: [] } as unknown as Schemas['Candidate']
  const fields = sceneDetails(s, m)
  expect(fields.map(f => [f.key, f.theirs[0].checked])).toEqual([['title', true], ['cover_from_match', false]])
  expect(matchChanges(fields, [[true], [true]])).toEqual({ title: 'Morning Ferry', cover_from_match: true })
})

it('offers a scene’s studio, ticked only when it has none', () => {
  const s = { title: '', cast: [], tags: [], links: [] } as unknown as Schemas['Scene']
  const m = (studio: unknown) => ({ id: 9, title: '', has_picture: false, pictures: [], more: { tags: [], links: [], studio }, performers: [] }) as unknown as Schemas['Candidate']
  const here = m({ id: 'x', name: 'Blue Harbour', here: { id: 4, name: 'Blue Harbour' } }), fresh = m({ id: 'x', name: 'Blue Harbour' })
  const body = (f: ReturnType<typeof sceneDetails>) => matchChanges(f, f.map(() => [true]))
  expect(sceneDetails(s, here)[0].theirs[0].checked).toBe(true)
  expect([body(sceneDetails(s, here)), body(sceneDetails(s, fresh))]).toEqual([{ studio: 4 }, { studio: { found: 'x' } }])
  const own = { ...s, studio: { id: 7, name: 'Paper Kite' } } as Schemas['Scene']
  expect(sceneDetails(own, here)).toMatchObject([{ ours: ['Paper Kite'], theirs: [{ checked: false }] }])
  expect(sceneDetails({ ...own, studio: { id: 4, name: 'blue harbour' } } as Schemas['Scene'], here)).toEqual([])
  expect(sceneDetails(s, m(null))).toEqual([])
})
