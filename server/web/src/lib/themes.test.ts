import { describe, expect, it } from 'vitest'
// @ts-expect-error The web app has no Node types; the tests run in Node.
import { readFileSync } from 'node:fs'
import { PAINTED } from './paintings'
import { BACKDROPS, CARDS, GROUPS, THEMES, backdrop, cards, theme } from './themes'

describe('themes', () => {
  it('keeps a known theme and falls back to the first one for anything else', () => {
    expect(theme('ember')).toBe('ember'); expect(theme('alcova')).toBe('alcova')
    expect(theme('no-such-theme')).toBe('aurora')
    expect(theme(undefined)).toBe('aurora')
    expect(theme('')).toBe('aurora')
    expect(theme('custom', true)).toBe('custom')
    expect(theme('custom', false)).toBe('aurora')
  })
  it('lays out cards as picked, or as they were while a theme decided it', () => {
    expect(cards('list', 'glass')).toBe('list')
    expect(cards('theme', 'glass')).toBe('glass')
    expect(cards(undefined, 'below')).toBe('below')
    expect(cards()).toBe('over')
    expect(cards('from-a-newer-version', 'also-new')).toBe(CARDS[0].id)
  })
  it('lists the themes by group, each group in one piece', () => {
    expect(THEMES.map(t => t.group)).toEqual(GROUPS.flatMap(g => THEMES.filter(t => t.group === g).map(t => t.group)))
  })
  it('gives a painting another name than any theme, as both are picked on one page', () => {
    const names: string[] = THEMES.map(t => t.name)
    expect(BACKDROPS.filter(b => PAINTED.includes(b.id) && names.includes(b.name)).map(b => b.name)).toEqual([])
  })
  it('draws the backdrop picked, or the one the theme names or has', () => {
    expect(backdrop('stars', 'lapis')).toBe('stars')
    expect(backdrop('theme', 'lapis')).toBe('lapis')
    expect(backdrop(undefined, 'contrast')).toBe('theme')
    // No night sky on a white page, unless it is asked for.
    expect([backdrop('theme', 'aurora'), backdrop('theme', 'aurora', undefined, true), backdrop('aurora', 'aurora', undefined, true), backdrop('theme', 'lapis', undefined, true)]).toEqual(['fells', 'daybreak', 'aurora', 'lapis'])
    expect(backdrop('from-a-newer-version', 'neon', 'layers')).toBe('layers')
  })
  it('can be read in light mode: small text, and the name on a glass label over a black picture', () => {
    const css: string = readFileSync(new URL('../themes.css', import.meta.url), 'utf8') + readFileSync(new URL('../app.css', import.meta.url), 'utf8')
    const parts = (c: string) => { const h = c.length < 6 ? c.replace(/[0-9a-f]/g, '$&$&') : c; return [1, 3, 5, 7].map(i => (h.slice(i, i + 2) ? parseInt(h.slice(i, i + 2), 16) / 255 : 1)) }
    const light = (c: number[]) => [0.2126, 0.7152, 0.0722].reduce((sum, w, i) => sum + w * (c[i] <= 0.04045 ? c[i] / 12.92 : ((c[i] + 0.055) / 1.055) ** 2.4), 0)
    const contrast = (a: number[], b: number[]) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
    for (const t of THEMES) {
      const v = Object.fromEntries([...css.split(`[data-theme=${t.id}][data-mode=light]{`)[1].split('}')[0].matchAll(/--(\w+):(#[0-9a-f]+)/g)].map(m => [m[1], parts(m[2])]))
      for (const k of ['ink', 'dim', 'accent', 'accent2', 'accent3', 'good', 'warn', 'bad', 'info']) expect(contrast(v[k], v.bg), `${t.id} ${k}`).toBeGreaterThanOrEqual(4.45)
      expect(contrast(v.dim, v.up), `${t.id} dim on a button`).toBeGreaterThanOrEqual(4.45)
      expect(contrast(v.accent, v.glass.slice(0, 3).map(x => x * v.glass[3])), `${t.id} label`).toBeGreaterThanOrEqual(4.45)
    }
  })
  it('has colours for every theme, in dark and in light', () => {
    const read = (f: string): string => readFileSync(new URL(f, import.meta.url), 'utf8'), css = read('../themes.css') + read('../app.css')
    for (const t of THEMES) {
      expect(css, t.id).toMatch(new RegExp(`\\[data-theme=${t.id}\\][,{]`))
      expect(css, t.id).toMatch(new RegExp(`\\[data-theme=${t.id}\\]\\[data-mode=light\\]`))
    }
  })
})
