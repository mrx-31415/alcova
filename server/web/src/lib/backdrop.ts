/** The shapes behind the page, on a field of 1600 by 1000. Drawn from a fixed seed, so a backdrop is the same on every visit; the colours are the theme's. */
export const FIELD = { w: 1600, h: 1000 }
/** Small and repeatable, which is all it has to be. */
export function dice(seed: number): () => number {
  return () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296 }
}
export const mix = (a: string, share: number, b: string) => `color-mix(in oklab,${a} ${Math.round(share)}%,${b})`
/** The main colour melts into the second from corner to corner, with a touch of the third in the last one: more of it, often a yellow, turns a dark page
 *  muddy. `much` is how far from the page's own colour, of what the mode allows (--deep). */
export function hue(x: number, y: number, much: number): string {
  const across = Math.min(1, Math.max(0, (x / FIELD.w) * 0.65 + (y / FIELD.h) * 0.35)), first = across < 0.65
  const pair = first ? mix('var(--accent)', 100 - (across / 0.65) * 100, 'var(--accent2)') : mix('var(--accent2)', 100 - ((across - 0.65) / 0.35) * 55, 'var(--accent3)')
  return `color-mix(in oklab,${pair} calc(var(--deep) * ${much.toFixed(2)}),var(--bg))`
}
/** `line` draws the path as a line that wide instead of filling it; `see` lets what is behind it through. Only thin lines go further from the page's colour than --deep. */
/** One of the theme's colours alone: where two of them overlap or mix, opposite ones turn grey. */
const tone = (colour: string, much: number) => `color-mix(in oklab,var(${colour}) calc(var(--deep) * ${much.toFixed(2)}),var(--bg))`
export type Shape = { d: string; fill: string; line?: number; see?: number }
export function facets(cols = 11, rows = 7): Shape[] {
  const r = dice(11), w = FIELD.w / cols, h = FIELD.h / rows, out: Shape[] = []
  const at = Array.from({ length: rows + 3 }, (_, j) => Array.from({ length: cols + 3 }, (_, i) => [(i - 1 + (r() - 0.5) * 0.85 + (j % 2) * 0.5) * w, (j - 1 + (r() - 0.5) * 0.85) * h] as const))
  for (let j = 0; j < rows + 2; j++) for (let i = 0; i < cols + 2; i++) {
    const [a, b, c, d] = [at[j][i], at[j][i + 1], at[j + 1][i], at[j + 1][i + 1]]
    for (const t of r() < 0.5 ? [[a, b, c], [b, d, c]] : [[a, b, d], [a, d, c]]) {
      const x = (t[0][0] + t[1][0] + t[2][0]) / 3, y = (t[0][1] + t[1][1] + t[2][1]) / 3
      out.push({ d: 'M' + t.map(p => p.map(Math.round).join(' ')).join('L') + 'z', fill: hue(x, y, 0.35 + r() * 0.65) })
    }
  }
  return out
}
export function layers(n = 7): Shape[] {
  const r = dice(5), out: Shape[] = []
  for (let k = 0; k < n; k++) {
    const base = (k + 0.35) * (FIELD.h / n), a = 60 + r() * 50, b = 25 + r() * 25, p = r() * 6.3, q = r() * 6.3
    const top = Array.from({ length: 41 }, (_, i) => { const x = i * 40; return `${x} ${Math.round(base + Math.sin(x / 330 + p) * a + Math.sin(x / 150 + q) * b - (x / FIELD.w) * 170)}` })
    out.push({ d: `M${top.join('L')}L${FIELD.w} ${FIELD.h}L0 ${FIELD.h}z`, fill: hue((k / n) * FIELD.w, (k / n) * FIELD.h, 0.2 + (0.8 * (k + 1)) / n) })
  }
  return out
}
export function stars(cols = 13, rows = 8): { dots: { x: number; y: number; r: number }[]; lines: { d: string; near: number }[] } {
  const r = dice(23), w = FIELD.w / cols, h = FIELD.h / rows
  const dots = Array.from({ length: cols * rows }, (_, i) => ({ x: Math.round(((i % cols) + r()) * w), y: Math.round((Math.floor(i / cols) + r()) * h), r: +(1.2 + r() * r() * 3).toFixed(1) })), lines: { d: string; near: number }[] = []
  dots.forEach((a, i) => dots.slice(i + 1).forEach(b => { const far = Math.hypot(a.x - b.x, a.y - b.y); if (far < 150) lines.push({ d: `M${a.x} ${a.y}L${b.x} ${b.y}`, near: +(1 - far / 150).toFixed(2) }) }))
  return { dots, lines }
}
export const round = (x: number, y: number, r: number) => `M${Math.round(x - r)} ${Math.round(y)}a${+r.toFixed(1)} ${+r.toFixed(1)} 0 1 0 ${+(2 * r).toFixed(1)} 0a${+r.toFixed(1)} ${+r.toFixed(1)} 0 1 0 ${-(2 * r).toFixed(1)} 0z`
export function rings(n = 11): Shape[] {
  return Array.from({ length: n }, (_, k) => { const left = 1 - k / n; return { d: round(FIELD.w * 0.93, FIELD.h * -0.06, 1950 * left), fill: hue(FIELD.w * left, FIELD.h * left, 0.12 + 0.88 * (k / (n - 1)) ** 1.2) } })
}
export function silk(n = 64): Shape[] {
  return Array.from({ length: n }, (_, k) => {
    const s = k / (n - 1), at = Array.from({ length: 41 }, (_, i) => { const x = i * 40, u = x / FIELD.w; return `${x} ${Math.round(90 + s * 960 + Math.sin(u * 5.2 + s * 2.6) * (210 - s * 90) + Math.sin(u * 10 - s * 4) * 50 - u * 160)}` })
    return { d: 'M' + at.join('L'), fill: hue(s * FIELD.w, s * FIELD.h, 1.7), line: 1.5, see: +(0.4 + 0.6 * Math.abs(Math.sin(s * Math.PI * 2.5))).toFixed(2) }
  })
}
export function bokeh(n = 34): Shape[] {
  const r = dice(41)
  return Array.from({ length: n }, () => { const x = r() * FIELD.w, y = r() * FIELD.h, big = 35 + r() * r() * 190; return { d: round(x, y, big), fill: tone(['--accent', '--accent', '--accent2', '--accent3'][Math.floor(r() * 4)], 0.75 + r() * 0.25), see: +(0.45 + r() * 0.5).toFixed(2) } })
}
export function beams(n = 12): Shape[] {
  const r = dice(8), out: Shape[] = []
  for (let k = 0, x = -500; k < n; k++) { const w = 70 + r() * 190; out.push({ d: `M${Math.round(x)} 1000L${Math.round(x + w)} 1000L${Math.round(x + w * 1.7 + 620)} 0L${Math.round(x + 620)} 0z`, fill: hue(x + 400, 400, 0.45 + r() * 0.55), see: +(0.35 + r() * 0.5).toFixed(2) }); x += w * 0.75 + r() * 90 }
  return out
}
/** Dots on a slanted grid that swell along a swirl, gathered in bands of one colour so there are few paths. */
export function halftone(step = 27, bands = 8): Shape[] {
  const d = Array.from({ length: bands }, () => '')
  for (let j = 0; j * step < FIELD.h + step; j++) for (let i = 0; i * step < FIELD.w + step; i++) {
    const x = (i + (j % 2) / 2) * step, y = j * step, dx = x - 1180, dy = y - 260, far = Math.hypot(dx, dy)
    const r = Math.max(0, (Math.sin(far / 105 - Math.atan2(dy, dx) * 2) * 0.5 + 0.5) * step * 0.4 * (1 - far / 1700))
    if (r > 1) d[Math.min(bands - 1, Math.max(0, Math.floor((x / (FIELD.w + step)) * bands)))] += round(x, y, r)
  }
  return d.map((all, k) => ({ d: all, fill: hue(((k + 0.5) / bands) * FIELD.w, 500, 0.6) }))
}
/** The ones made of shapes, by name. The gradient is only colours, and the constellation has points too. */
export const DRAWN: Record<string, () => Shape[]> = { facets, layers, rings, silk, bokeh, beams, halftone }
/** Glowing specks: where each starts, how far it goes, and how long it takes. From a fire they rise and spread; adrift they wander. */
export function specks(kind: 'rise' | 'drift', n: number) {
  const r = dice(kind === 'rise' ? 77 : 78), rise = kind === 'rise'
  return Array.from({ length: n }, () => { const takes = Math.round((rise ? 11 : 16) + r() * 14); return { x: Math.round(rise ? 1085 + (r() - 0.5) * 130 : r() * FIELD.w), y: Math.round(rise ? 610 - r() * 50 : 360 + r() * 560), size: +((rise ? 2.2 : 3.6) + r() * r() * 3).toFixed(1), dx: Math.round((r() - (rise ? 0.6 : 0.5)) * (rise ? 420 : 170)), dy: Math.round(rise ? -180 - r() * 380 : -40 - r() * 130), see: +(0.35 + r() * 0.55).toFixed(2), takes, from: Math.round(r() * takes) } })
}
