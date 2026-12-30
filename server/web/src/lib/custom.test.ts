import { describe, expect, it } from 'vitest'
// @ts-expect-error The web app has no Node types; the tests run in Node.
import { readFileSync } from 'node:fs'
import { COLOURS, contrast, parse, read, rules, unreadable, write, type Colour, type Mode, type Palette } from './custom'
import { THEMES } from './themes'

const css: string = readFileSync(new URL('../app.css', import.meta.url), 'utf8') + readFileSync(new URL('../themes.css', import.meta.url), 'utf8')
/** A theme's colours as the stylesheets give them: its own rules on top of today's, as in the browser. */
function palette(id: string, mode: Mode): Palette {
  const out: Record<string, string> = {}
  const take = (sel: RegExp) => { for (const m of css.matchAll(sel)) for (const [, k, x] of m[1].matchAll(/--([a-z0-9]+):([^;}]+)/g)) if (k in COLOURS) out[k] = x }
  take(/:root,\[data-theme=alcova\]\{([^}]*)\}/g)
  if (mode === 'light') take(/\[data-mode=light\],\[data-theme=alcova\]\[data-mode=light\]\{([^}]*)\}/g)
  if (id !== 'alcova') { take(new RegExp(`(?:^|\\})\\[data-theme=${id}\\]\\{([^}]*)\\}`, 'gm')); if (mode === 'light') take(new RegExp(`\\[data-theme=${id}\\]\\[data-mode=light\\]\\{([^}]*)\\}`, 'g')) }
  for (const k of ['edge', 'grid', 'glow', 'grain'] as Colour[]) if (!out[k] || out[k] === 'transparent') out[k] = '#0000'
  return out as Palette
}
const both = (id: string) => ({ dark: palette(id, 'dark'), light: palette(id, 'light') })
const minimal = 'alcova-theme = 1\nname = "Harbour"\n'

describe('custom themes', () => {
  it('reads a minimal file, based on today\'s look', () => {
    expect(parse(minimal)).toEqual({ ok: true, theme: { name: 'Harbour', base: 'alcova', dark: {}, light: {}, shape: {} }, skipped: [] })
    expect(write({ name: 'Harbour', base: 'alcova', dark: {}, light: {}, shape: {} })).toBe('alcova-theme = 1\nname = "Harbour"\nbased-on = "alcova"\n')
  })
  it('reads every part, and writes it back the same', () => {
    const text = `alcova-theme = 1
name = "Harbour"
by = "ada"
based-on = "ember" # comments are fine
[dark]
accent = "#FF8A3D"
accent2 = "#7fc8ff"
[light]
bg = "#fff"
[shape]
corners = 10
blur = 0
headings = "narrow"
font = "mono"
capitals = true
cards = "list"
backdrop = "swell"
[backdrop]
draw = 12
strength = 80
mirrored = true
`
    const r = parse(text)
    expect(r.ok).toBe(true)
    if (!r.ok) return
    expect(r.theme.dark.accent).toBe('#ff8a3d')
    expect(r.theme.by).toBe('ada')
    expect(r.theme.shape).toEqual({ corners: 10, blur: 0, headings: 'narrow', font: 'mono', capitals: true, cards: 'list', backdrop: 'swell' })
    expect(r.theme.tune).toEqual({ draw: 12, strength: 80, mirrored: true })
    expect(parse(write(r.theme))).toEqual(r)
  })
  it('refuses an unknown version, and says why', () => {
    const r = parse('alcova-theme = 2\nname = "x"')
    expect(r).toEqual({ ok: false, problems: ['Theme files of version 2 are unknown here'] })
    expect(parse('name = "x"')).toEqual({ ok: false, problems: ['The file needs alcova-theme = 1 at the top'] })
  })
  it('refuses CSS, web addresses and anything that is not a plain colour', () => {
    for (const bad of ['url(https://example.com/x.png)', 'red', 'var(--accent)', '#12345', '#0d181b;background:url(//example.com)', 'rgb(0,0,0)'])
      expect(parse(`${minimal}[dark]\nbg = "${bad}"`).ok, bad).toBe(false)
    expect(parse(`${minimal}[dark]\nbg = "#000"}body{background:red`).ok).toBe(false)
    expect(parse(`${minimal}[dark]\nbackground-image = "#000"`)).toMatchObject({ ok: true, theme: { dark: {} }, skipped: ['[dark] background-image'] })
  })
  it('lists every problem in a partly broken file, and keeps nothing from it', () => {
    const r = parse(`alcova-theme = 1
name = ""
by = 5
based-on = 3
[dark]
accent = 12
[shape]
corners = 99
blur = "lots"
headings = 1
font = true
capitals = "yes"
cards = 2
backdrop = false
what is this
[dark]
[backdrop]
draw = -1
mirrored = 3
`)
    expect(r.ok).toBe(false)
    if (r.ok) return
    expect(r.problems).toEqual(expect.arrayContaining([
      'name needs to be some text, at most 40 characters', 'by needs to be some text, at most 40 characters', expect.stringContaining('based-on can be aurora, alcova'),
      '[dark] accent needs a colour like "#1e333a"', '[shape] corners needs a whole number from 6 to 20', '[shape] blur needs a whole number from 0 to 40',
      '[shape] headings can be normal, condensed, narrow', '[shape] font can be archivo, serif, mono', '[shape] capitals is true or false',
      '[shape] cards can be below, over, glass, big, list', expect.stringMatching(/^\[shape\] backdrop can be plain, .*grain$/), 'Line 15: not understood', 'Line 16: [dark] comes twice', '[backdrop] draw needs a whole number from 0 to 99999', '[backdrop] mirrored is true or false',
    ]))
  })
  it('leaves out what a newer version added, says so, and uses the rest', () => {
    const r = parse(`${minimal}based-on = "from-later"\nmood = "calm"\n[dark]\naccent = "#ff8a3d"\nsparkle = "#fff"\n[shape]\ncorners = 8\nbackdrop = "moonlight"\nshadow = 1\n[backdrop]\nsparkle = 2\n[sound]\nclick = true`)
    expect(r).toEqual({ ok: true, theme: { name: 'Harbour', base: 'alcova', dark: { accent: '#ff8a3d' }, light: {}, shape: { corners: 8 } }, skipped: ['based-on "from-later"', 'mood', '[sound]', '[dark] sparkle', '[shape] backdrop "moonlight"', '[shape] shadow', '[backdrop] sparkle'] })
  })
  it('refuses keys given twice and files that are far too long', () => {
    expect(read('a = 1\na = 2').problems).toEqual(['Line 2: a comes twice'])
    expect(parse('#'.repeat(20_001))).toEqual({ ok: false, problems: ['The file is too long for a theme'] })
  })
  it('measures contrast as WCAG does, also for see-through colours', () => {
    expect(contrast('#fff', '#000', '#000')).toBeCloseTo(21)
    expect(contrast('#000', '#000', '#000')).toBeCloseTo(1)
    expect(contrast('#ffffff00', '#000', '#000')).toBeCloseTo(1)
    expect(contrast('#777', '#fff', '#fff')).toBeCloseTo(4.48, 1)
  })
  it('passes every ready-made theme, so the rules are fair', () => {
    expect(THEMES.flatMap(t => (['dark', 'light'] as const).flatMap(mode => unreadable(palette(t.id, mode), mode).map(p => `${t.id} ${p}`)))).toEqual([])
  })
  it('warns of colour pairs that are hard to read, in either mode', () => {
    const r = parse(`${minimal}[dark]\nink = "#1e333a"\n[light]\non = "#7f66c8"`)
    expect(r.ok).toBe(true)
    if (!r.ok) return
    const { warnings } = rules(r.theme, both('alcova'), {})
    expect(warnings).toEqual(expect.arrayContaining([expect.stringMatching(/^Dark: text on background is 1\.\d to 1, and needs 4\.5$/), expect.stringMatching(/^Light: text on the main colour is \d\.\d to 1, and needs 4\.5$/)]))
  })
  it('makes rules from the base and the file, and nothing else', () => {
    const r = parse(`alcova-theme = 1\nname = "x"\nbased-on = "ember"\n[dark]\naccent = "#ffaa55"\n[shape]\ncorners = 8\nheadings = "normal"\nfont = "serif"\ncapitals = false\nblur = 4`)
    if (!r.ok) throw new Error(r.problems.join())
    const { css: out, warnings } = rules(r.theme, both('ember'), { '--r': '10px', '--rs': '0.833', '--hgrad': 'none' })
    expect(warnings).toEqual([])
    expect(out).toContain('--accent:#ffaa55')
    expect(out).toContain(`--bg:${palette('ember', 'dark').bg}`)
    expect(out).toContain('--r:8px;--rs:0.667;')
    expect(out).toContain('--tight:100%;--font:ui-serif')
    expect(out).toContain('--case:none;--track:0em')
    expect(out).toMatch(/^\[data-theme=custom\]\[data-theme=custom\]\{[^{}]*\}\[data-theme=custom\]\[data-theme=custom\]\[data-mode=light\]\{[^{}]*\}$/)
    expect(out).not.toMatch(/url|@import|expression/i)
    const caps = parse(`${minimal}[shape]\ncapitals = true`)
    if (caps.ok) expect(rules(caps.theme, both('alcova'), {}).css).toContain('--case:uppercase;--track:.04em')
  })
})
