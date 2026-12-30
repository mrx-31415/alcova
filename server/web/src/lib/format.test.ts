import { describe, expect, it } from 'vitest'
import { ago, bytes, clock, day, found, lengths, lines, num, place, time, together, took, initials, tint, inTrash } from './format'
it('says times and dates', () => {
  expect([time(65), time(3725), time(0), time(null), time(59.6)]).toEqual(['1:05', '1:02:05', '0:00', '', '1:00'])
  expect([day('2019-04-30'), day('2019-04'), day('2019'), day(null)]).toEqual(['30 Apr 2019', 'Apr 2019', '2019', ''])
  expect([5, 60, 7200, 90000].map(s => ago(100000 - s, 100000))).toEqual(['just now', '1 minute ago', '2 hours ago', '1 day ago'])
})
it('compares the length of a match with a file', () => {
  expect([lengths(null, 60), lengths(60, undefined), lengths(0, 60)]).toEqual([null, null, null])
  expect([lengths(600, 600.4), lengths(600, 605)]).toEqual([{ fits: true, says: 'Same length' }, { fits: true, says: 'About the same length' }])
  expect([lengths(600, 580), lengths(600, 689), lengths(600, 1020), lengths(6000, 600)].map(l => l?.says)).toEqual(['20 seconds shorter', '89 seconds longer', '7 minutes longer', '90 minutes shorter'])
  expect(lengths(600, 580)?.fits).toBe(false)
})
it('says numbers and lists', () => {
  expect([num(24371), lines(1080), lines(2160), lines(null)]).toEqual(['24,371', '1080p', '4K', null])
  expect([together(['a']), together(['a', 'b']), together(['a', 'b', 'c'])]).toEqual(['a', 'a and b', 'a, b and c'])
})
it('says sizes and what a scan found', () => {
  expect([0, 999, 1500, 25e6, 5.24e12, 1e18].map(bytes)).toEqual(['0 bytes', '999 bytes', '1.5 kB', '25 MB', '5.2 TB', '1000 PB'])
  expect(found({ added: 1200, moved: 1, missing: 2 })).toBe('1,200 new, 1 moved and 2 gone')
  expect([found({}), found({ offline: 1 }), found({ changed: 1, offline: 2 })]).toEqual(['nothing new', 'a folder can’t be reached', '1 changed and 2 folders can’t be reached'])
})
it('says how long something took', () => {
  expect([0, 134, 584, 994, 996, 18_500, 125_000].map(took)).toEqual(['0.01 s', '0.13 s', '0.58 s', '0.99 s', '1.0 s', '18.5 s', '2:05 minutes'])
})

it('places in a video, to a tenth of a second, and back', () => {
  expect([clock(0), clock(62.54), clock(3661.96), clock(-3)]).toEqual(['0:00.0', '1:02.5', '1:01:02.0', '0:00.0'])
  expect([place('62.5'), place(' 1:02.5 '), place('1:01:02'), place('1:2')]).toEqual([62.5, 62.5, 3662, 62])
  expect([place(''), place('a'), place('1:2:3:4'), place('-1'), place('1::2')]).toEqual([null, null, null, null, null])
})

describe('people without a photo', () => {
  it('get the initials of their first and last name', () => {
    expect(initials('Ada Birch')).toBe('AB')
    expect(initials('  ada  maria van birch ')).toBe('AB')
    expect(initials('Åsa')).toBe('Å')
    expect(initials('𝒳enia Moor')).toBe('𝒳M')
    expect(initials('')).toBe('')
  })
  it('get a colour that stays theirs, and not all the same one', () => {
    expect(tint('Ada Birch')).toBe(tint('Ada Birch'))
    expect(new Set(['Ada Birch', 'Dora Vale', 'Edda Frost', 'Cleo Marsh', 'Felix Moor', 'Bea Linden'].map(tint)).size).toBeGreaterThan(2)
  })
})
it('says what the trash still means', () => { expect('1 file moved to the trash' + inTrash(1)).toBe('1 file moved to the trash. It takes up space until you empty it.'); expect(inTrash(2)).toContain('They take') })
