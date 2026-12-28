import { describe, expect, it } from 'vitest'
// @ts-expect-error The web app has no Node types; the tests run in Node.
import { readFileSync } from 'node:fs'
import { THEMES, backdrop, cards, theme } from './themes'

describe('themes', () => {
  it('keeps a known theme and falls back to the first one for anything else', () => {
    expect(theme('ember')).toBe('ember'); expect(theme('alcova')).toBe('alcova')
    expect(theme('no-such-theme')).toBe('aurora')
    expect(theme(undefined)).toBe('aurora')
    expect(theme('')).toBe('aurora')
    expect(theme('custom', true)).toBe('custom')
    expect(theme('custom', false)).toBe('aurora')
  })
  it('lays out cards as picked, or as the theme suggests', () => {
    expect(cards('list', 'alcova')).toBe('list')
    expect(cards('theme', 'onyx')).toBe('list')
    expect(cards(undefined, 'alcova')).toBe('over')
    expect(cards('from-a-newer-version', 'neon')).toBe('glass')
    expect(cards('theme', 'alcova', 'big')).toBe('big')
    expect(cards('over', 'alcova', 'big')).toBe('over')
  })
  it('draws the backdrop picked, or the one the theme names or has', () => {
    expect(backdrop('stars', 'lapis')).toBe('stars')
    expect(backdrop('theme', 'lapis')).toBe('facets')
    expect(backdrop(undefined, 'neon')).toBe('theme')
    // No night sky on a white page, unless it is asked for.
    expect([backdrop('theme', 'aurora'), backdrop('theme', 'aurora', undefined, true), backdrop('aurora', 'aurora', undefined, true), backdrop('theme', 'lapis', undefined, true)]).toEqual(['aurora', 'soft', 'aurora', 'facets'])
    expect(backdrop('from-a-newer-version', 'neon', 'layers')).toBe('layers')
  })
  it('has colours for every theme, in dark and in light', () => {
    const read = (f: string): string => readFileSync(new URL(f, import.meta.url), 'utf8'), css = read('../themes.css') + read('../app.css')
    for (const t of THEMES) {
      expect(css, t.id).toMatch(new RegExp(`\\[data-theme=${t.id}\\][,{]`))
      expect(css, t.id).toMatch(new RegExp(`\\[data-theme=${t.id}\\]\\[data-mode=light\\]`))
    }
  })
})
