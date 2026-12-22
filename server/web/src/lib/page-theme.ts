/** Your own theme on the page: the browser's half of custom.ts. */
import { COLOURS, SHAPE_VARS, parse, rules, type Custom, type Mode, type Palette } from './custom'
import type { Theme } from './themes'

/** A ready-made theme's values as the stylesheet has them, read from a hidden element that wears it. */
export function baseOf(id: Theme): { palette: Record<Mode, Palette>, shape: Record<string, string> } {
  const el = document.createElement('div'); el.hidden = true; el.dataset.theme = id
  ;(document.body ?? document.documentElement).append(el)
  const hex = (x: string) => (/^#[0-9a-f]{3,8}$/i.test(x) ? x.toLowerCase() : '#0000')
  const read = (mode: Mode) => { el.dataset.mode = mode; const cs = getComputedStyle(el); return Object.fromEntries(Object.keys(COLOURS).map(k => [k, hex(cs.getPropertyValue('--' + k).trim())])) as Palette }
  const palette = { dark: read('dark'), light: read('light') }
  el.dataset.mode = 'dark'
  const cs = getComputedStyle(el), shape = Object.fromEntries(SHAPE_VARS.map(v => [v, cs.getPropertyValue(v).trim()]).filter(([, x]) => x))
  el.remove()
  return { palette, shape }
}

/** The page's rules for a theme, or what keeps it from being used. */
export function build(t: Custom, as = 'custom'): { css: string, problems: string[] } {
  const b = baseOf(t.base)
  return rules(t, b.palette, b.shape, as)
}
export function put(id: string, css: string | null) {
  let el = document.getElementById(id)
  if (css === null) { el?.remove(); return }
  if (!el) { el = document.createElement('style'); el.id = id; document.head.append(el) }
  if (el.textContent !== css) el.textContent = css
}

/** A file to keep: the theme, or every reason it can't be used. */
export function check(text: string): { ok: true, theme: Custom, css: string } | { ok: false, problems: string[] } {
  const r = parse(text)
  if (!r.ok) return r
  const { css, problems } = build(r.theme)
  return problems.length ? { ok: false, problems } : { ok: true, theme: r.theme, css }
}
