/** Your own theme, as a small TOML file. Nothing in it reaches the page unless the whole file passes:
 *  colours are plain hex values, everything else is a number in a range or a word from a short list,
 *  so a file can neither load anything from another site nor carry CSS of its own. */
import { setting, type Tune } from './tune'
import { BACKDROPS, CARDS, THEMES, type Cards, type Texture, type Theme } from './themes'

export const VERSION = 1
/** The colours a file may set, with the words the editor uses for them. */
export const COLOURS = {
  bg: 'Background', bg2: 'Panels and cards', up: 'Buttons and fields', ink: 'Text', dim: 'Quiet text', line: 'Lines',
  accent: 'Main colour', on: 'Text on the main colour', accent2: 'Second colour: moments', accent3: 'Third colour: ratings',
  glass: 'Top bar', glow: 'Glow behind the page', grid: 'Grid behind the page', grain: 'Film grain behind the page', edge: 'Panel outline',
  good: 'Good', warn: 'Warnings', bad: 'Errors', info: 'Notes',
} as const
export type Colour = keyof typeof COLOURS
export type Palette = Record<Colour, string>
export type Mode = 'dark' | 'light'
export const HEADINGS = { normal: '100%', condensed: '74%', narrow: '62%' } as const
export const FONTS = { archivo: 'Archivo,system-ui,sans-serif', serif: "ui-serif,'Iowan Old Style',Charter,Georgia,serif", mono: "ui-monospace,'SF Mono',Menlo,Consolas,monospace" } as const
export interface Shape { corners?: number, blur?: number, headings?: keyof typeof HEADINGS, font?: keyof typeof FONTS, capitals?: boolean, cards?: Exclude<Cards, 'theme'>, backdrop?: Texture }
export interface Custom { name: string, by?: string, base: Theme, dark: Partial<Palette>, light: Partial<Palette>, shape: Shape, /** How its backdrop is set. */ tune?: Tune }
/** `skipped` is what a newer version's file has that this one doesn't know: left out and said, so the rest still works. */
type Result = { ok: true, theme: Custom, skipped: string[] } | { ok: false, problems: string[] }

const HEX = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i
const RANGES = { corners: [6, 20], blur: [0, 40] } as const

/** The small part of TOML a theme needs: sections, and keys with text, whole numbers or yes/no. */
export function read(text: string): { values: Record<string, Record<string, string | number | boolean>>, problems: string[] } {
  const values: Record<string, Record<string, string | number | boolean>> = { '': {} }, problems: string[] = []
  let section = ''
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.replace(/^\s+|\s+$/g, ''), at = `Line ${i + 1}`
    if (!line || line.startsWith('#')) return
    const head = /^\[([a-z]+)\]\s*(#.*)?$/.exec(line)
    if (head) { section = head[1]; if (values[section]) problems.push(`${at}: [${section}] comes twice`); else values[section] = {}; return }
    const kv = /^([a-z][a-z0-9-]*)\s*=\s*("[^"\\]*"|-?\d+|true|false)\s*(#.*)?$/.exec(line)
    if (!kv) { problems.push(`${at}: not understood`); return }
    const [, k, v] = kv
    if (k in values[section]) problems.push(`${at}: ${k} comes twice`)
    values[section][k] = v.startsWith('"') ? v.slice(1, -1) : v === 'true' ? true : v === 'false' ? false : Number(v)
  })
  return { values, problems }
}

export function parse(text: string): Result {
  if (text.length > 20_000) return { ok: false, problems: ['The file is too long for a theme'] }
  const { values: v, problems } = read(text), top = v[''], skipped: string[] = []
  const known = <T extends string>(where: string, x: unknown, all: readonly T[]): T | undefined => {
    if (typeof x !== 'string') { problems.push(`${where} can be ${all.join(', ')}`); return }
    if ((all as readonly string[]).includes(x)) return x as T
    skipped.push(`${where} "${x}"`)
  }
  if (top['alcova-theme'] !== VERSION) problems.push(top['alcova-theme'] === undefined ? 'The file needs alcova-theme = 1 at the top' : `Theme files of version ${top['alcova-theme']} are unknown here`)
  const name = top.name
  if (typeof name !== 'string' || !name.trim() || name.length > 40) problems.push('name needs to be some text, at most 40 characters')
  const by = top.by
  if (by !== undefined && (typeof by !== 'string' || by.length > 40)) problems.push('by needs to be some text, at most 40 characters')
  const base = known('based-on', top['based-on'] ?? 'alcova', THEMES.map(t => t.id)) ?? 'alcova'
  for (const k of Object.keys(top)) if (!['alcova-theme', 'name', 'by', 'based-on'].includes(k)) skipped.push(k)
  for (const s of Object.keys(v)) if (!['', 'dark', 'light', 'shape', 'backdrop'].includes(s)) skipped.push(`[${s}]`)
  const palette = (mode: Mode) => {
    const out: Partial<Palette> = {}
    for (const [k, c] of Object.entries(v[mode] ?? {})) {
      if (!(k in COLOURS)) skipped.push(`[${mode}] ${k}`)
      else if (typeof c !== 'string' || !HEX.test(c)) problems.push(`[${mode}] ${k} needs a colour like "#1e333a"`)
      else out[k as Colour] = c.toLowerCase()
    }
    return out
  }
  const dark = palette('dark'), light = palette('light'), shape: Shape = {}
  for (const [k, x] of Object.entries(v.shape ?? {})) {
    if (k === 'corners' || k === 'blur') {
      const [lo, hi] = RANGES[k]
      if (typeof x !== 'number' || x < lo || x > hi) problems.push(`[shape] ${k} needs a whole number from ${lo} to ${hi}`); else shape[k] = x
    } else if (k === 'headings') shape.headings = known('[shape] headings', x, Object.keys(HEADINGS) as (keyof typeof HEADINGS)[])
    else if (k === 'font') shape.font = known('[shape] font', x, Object.keys(FONTS) as (keyof typeof FONTS)[])
    else if (k === 'backdrop') shape.backdrop = known('[shape] backdrop', x, BACKDROPS.map(b => b.id).filter((b): b is Texture => b !== 'theme'))
    else if (k === 'cards') shape.cards = known('[shape] cards', x, CARDS.map(c => c.id).filter((c): c is Exclude<Cards, 'theme'> => c !== 'theme'))
    else if (k === 'capitals') { if (typeof x === 'boolean') shape.capitals = x; else problems.push('[shape] capitals is true or false') }
    else skipped.push(`[shape] ${k}`)
  }
  let tune: Tune = {}
  for (const [k, x] of Object.entries(v.backdrop ?? {})) {
    const s = setting(k, x)
    if (!s) skipped.push(`[backdrop] ${k}`); else if ('ok' in s) tune = { ...tune, ...s.ok }; else problems.push(`[backdrop] ${k} ${s.needs}`)
  }
  return problems.length ? { ok: false, problems } : { ok: true, theme: { name: (name as string).trim(), ...(by ? { by: by as string } : {}), base, dark, light, shape, ...(Object.keys(tune).length ? { tune } : {}) }, skipped }
}

/** Back to a file, for downloading and for the editor, which keeps the file as what it saves. */
export function write(t: Custom): string {
  const lines = [`alcova-theme = ${VERSION}`, `name = "${t.name.replace(/["\\]/g, '')}"`, ...(t.by ? [`by = "${t.by.replace(/["\\]/g, '')}"`] : []), `based-on = "${t.base}"`]
  for (const mode of ['dark', 'light'] as const) {
    const keys = (Object.keys(COLOURS) as Colour[]).filter(k => t[mode][k])
    if (keys.length) lines.push('', `[${mode}]`, ...keys.map(k => `${k} = "${t[mode][k]}"`))
  }
  const s = Object.entries(t.shape).filter(([, x]) => x !== undefined)
  if (s.length) lines.push('', '[shape]', ...s.map(([k, x]) => `${k} = ${typeof x === 'string' ? `"${x}"` : x}`))
  const tune = Object.entries(t.tune ?? {}).filter(([, x]) => x !== undefined)
  if (tune.length) lines.push('', '[backdrop]', ...tune.map(([k, x]) => `${k} = ${x}`))
  return lines.join('\n') + '\n'
}

/** Red, green, blue and alpha, 0 to 1. */
function rgba(hex: string): [number, number, number, number] {
  let h = hex.slice(1)
  if (h.length <= 4) h = [...h].map(c => c + c).join('')
  const n = (i: number) => parseInt(h.slice(i, i + 2), 16) / 255
  return [n(0), n(2), n(4), h.length === 8 ? n(6) : 1]
}
function over(top: string, under: string): [number, number, number] {
  const [r, g, b, a] = rgba(top), [r2, g2, b2] = rgba(under)
  return [r * a + r2 * (1 - a), g * a + g2 * (1 - a), b * a + b2 * (1 - a)]
}
const lum = ([r, g, b]: [number, number, number]) => { const f = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4); return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b) }
/** How readable one colour is on another, as in WCAG: 1 to 21. A see-through colour is first laid over the page. */
export function contrast(fg: string, bgc: string, page: string): number {
  const b = over(bgc, page), f = over(fg, '#' + b.map(c => Math.round(c * 255).toString(16).padStart(2, '0')).join(''))
  const [hi, lo] = [lum(f), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

/** The pairs that should stay readable, as WCAG asks: text 4.5 to 1, marks and outlines 3 to 1. A theme that misses is still yours to keep; the editor says which pair. */
export const PAIRS: [Colour, Colour, number][] = [
  ['ink', 'bg', 4.5], ['ink', 'bg2', 4.5], ['ink', 'up', 4.5], ['dim', 'bg', 4.5], ['dim', 'bg2', 4.5], ['on', 'accent', 4.5],
  ['bad', 'bg', 4.5], ['accent', 'bg', 3], ['accent2', 'bg', 3], ['accent3', 'bg', 3], ['good', 'bg', 3], ['warn', 'bg', 3], ['info', 'bg', 3],
]
export function unreadable(p: Palette, mode: Mode): string[] {
  return PAIRS.flatMap(([f, b, need]) => {
    const got = contrast(p[f], p[b], p.bg)
    const what = f === 'on' ? COLOURS.on.toLowerCase() : `${COLOURS[f].toLowerCase()} on ${COLOURS[b].toLowerCase()}`
    return got < need ? [`${mode === 'dark' ? 'Dark' : 'Light'}: ${what} is ${got.toFixed(1)} to 1, and needs ${need}`] : []
  })
}

/** What a ready-made theme sets, besides colours, that a custom one copies from its base. */
export const SHAPE_VARS = ['--r', '--rs', '--tight', '--font', '--blur', '--hglow', '--hgrad', '--hfill', '--case', '--track'] as const

/** The rules for [data-theme=custom], from the base's own values with the file's on top. Every value is one this file
 *  checked, or one read from the app's own stylesheet. */
export function rules(t: Custom, base: Record<Mode, Palette>, baseShape: Record<string, string>, as = 'custom'): { css: string, warnings: string[] } {
  const full = (m: Mode) => ({ ...base[m], ...t[m] }) as Palette
  const dark = full('dark'), light = full('light'), warnings = [...unreadable(dark, 'dark'), ...unreadable(light, 'light')]
  const shape: Record<string, string> = { ...baseShape }
  // --rs scales every fixed rounding in the app, from buttons to the top bar, with 12 px as today's look.
  if (t.shape.corners !== undefined) { shape['--r'] = `${t.shape.corners}px`; shape['--rs'] = String(+(t.shape.corners / 12).toFixed(3)) }
  if (t.shape.blur !== undefined) shape['--blur'] = `${t.shape.blur}px`
  if (t.shape.headings) shape['--tight'] = HEADINGS[t.shape.headings]
  if (t.shape.font) shape['--font'] = FONTS[t.shape.font]
  if (t.shape.capitals !== undefined) { shape['--case'] = t.shape.capitals ? 'uppercase' : 'none'; shape['--track'] = t.shape.capitals ? '.04em' : '0em' }
  const decl = (o: Record<string, string>) => Object.entries(o).map(([k, x]) => `${k}:${x}`).join(';')
  const colours = (p: Palette) => decl(Object.fromEntries(Object.entries(p).map(([k, x]) => [`--${k}`, x])))
  // Doubled, so these win over the app's own rules (:root, [data-theme], [data-mode=light]) whichever loads first.
  const sel = `[data-theme=${as}][data-theme=${as}]`
  return { css: `${sel}{${decl(shape)};${colours(dark)}}${sel}[data-mode=light]{${colours(light)}}`, warnings }
}
