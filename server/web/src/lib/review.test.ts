import { describe, expect, it } from 'vitest'
import { lengths, names } from './review'

describe('comparing a found scene with the file', () => {
  it('says how far apart the lengths are', () => {
    expect(lengths(1452, 1452.4)).toEqual({ mark: 'same', note: '' })
    expect(lengths(1452, 1450)).toEqual({ mark: 'close', note: '2 s apart' })
    expect(lengths(100, 130)).toEqual({ mark: 'other', note: '30 s longer' })
    expect(lengths(2556, 1452)).toEqual({ mark: 'other', note: '18 min shorter' })
    expect(lengths(null, 10)).toEqual({ mark: 'unknown', note: '' })
    expect(lengths(10, null)).toEqual({ mark: 'unknown', note: '' })
  })
  it('reads the file name like a title', () => {
    expect(names('After the rain.mp4', 'After the Rain')).toBe('same')
    expect(names('after_the_rain_final.mkv', 'After the Rain')).toBe('close')
    expect(names('IMG_4471.mp4', 'The Quiet Ferry')).toBe('other')
    expect(names('a.mp4', null)).toBe('unknown')
    expect(names('a.mp4', '!!')).toBe('unknown')
  })
})
