/** Backdrops with depth: planes behind each other, lit from one side, that shift a little as the page scrolls. Drawn on the field of backdrop.ts, from
 *  fixed seeds, in the theme's colours. Opposite colours turn grey where they mix, so a shape has one of them, and fades to nothing or the page's own. */
import { FIELD, dice, mix, round } from './backdrop'
/** Where along the fade, the colour, and how much of it shows as a share of --deep; without the last it is solid. */
export type Stop = [at: number, colour: string, see?: number]
/** Straight, from one point to another (in shares of the shape with `own`), or round. */
export type Fade = { stops: Stop[]; line?: [number, number, number, number]; own?: boolean; round?: [number, number, number] }
export type Piece = { d: string; fill?: string | Fade; stroke?: string | Fade; width?: number; sunk?: boolean }
/** How far it goes over a long scroll: up and sideways in pixels, or turning in degrees about a point of the field. */
export type Plane = { up: number; side?: number; turn?: number; about?: [number, number]; pieces: Piece[] }
/** `focus` is the part a narrow screen shows: how far from the left. */
export type Scene = { focus: number; planes: Plane[] }

const { w: W, h: H } = FIELD, TAU = Math.PI * 2
const A = 'var(--accent)', B = 'var(--accent2)', C = 'var(--accent3)'
const solid = (colour: string, much: number) => `color-mix(in oklab,${colour} min(100%,calc(var(--deep) * ${much.toFixed(2)})),var(--bg))`
const glow = (x: number, y: number, r: number, stops: Stop[]): Piece => ({ d: round(x, y, r), fill: { round: [x, y, r], stops } })
const path = (points: (readonly [number, number])[]) => 'M' + points.map(([x, y]) => `${+x.toFixed(1)} ${+y.toFixed(1)}`).join('L')

/** Long slopes with finer and finer breaks: halve every stretch and move its middle, less each time. */
function ridge(r: () => number, peaks: number): number[] {
  let v = Array.from({ length: peaks * 2 + 1 }, (_, i) => (i % 2 ? 0.62 + r() * 0.38 : r() * 0.4))
  for (let much = 0.2; v.length < 520; much /= 2) v = v.flatMap((y, i) => (i + 1 < v.length ? [y, (y + v[i + 1]) / 2 + (r() - 0.5) * much] : [y]))
  return v
}
export function ridgelines(n = 6): Scene {
  const planes: Plane[] = [
    { up: 0, pieces: [{ d: 'M-100 -100H1700V1200H-100z', fill: { line: [0, -100, 0, 1200], stops: [[0, solid(A, 0.15)], [0.5, solid(B, 0.7)], [1, solid(B, 0.5)]] } }] },
    { up: -45, pieces: [glow(1120, 215, 560, [[0, C, 1.7], [0.4, C, 0.5], [1, C, 0]]), { d: round(1120, 215, 74), fill: solid(C, 2.7) }] },
  ]
  for (let k = 0; k < n; k++) {
    const near = k / (n - 1), v = ridge(dice(210 + k * 7), 3 + (k % 3)), base = 470 + 500 * near ** 1.1, tall = 260 - near * 40, much = 1.5 * (1 - near) ** 0.9 + 0.1
    // Far ones are pale with air, near ones dark, and mist lies at the foot of each.
    const foot = k < n - 1 ? much * 0.45 + 0.55 * (1 - near) : 0.02
    planes.push({ up: 10 + 130 * near ** 1.4, pieces: [{ d: path(v.map((y, i) => [-60 + (i / (v.length - 1)) * (W + 120), base - y * tall])) + 'V1500H-60z', fill: { line: [0, base - tall, 0, base + 130], stops: [[0, solid(A, much)], [1, solid(A, foot)]] } }] })
  }
  return { focus: 1060, planes }
}
export function swell(n = 7): Scene {
  const r = dice(9), planes: Plane[] = [{ up: 0, pieces: [glow(1250, 60, 900, [[0, B, 1.1], [1, B, 0]])] }]
  for (let k = 0; k < n; k++) {
    const near = k / (n - 1), base = 170 + 730 * near ** 1.08, a = 46 + near * 44, p = r() * TAU, q = r() * TAU, long = 820 + r() * 420, lit = 0.2 + r() * 0.6, c = k === 1 ? B : A
    const crest = path(Array.from({ length: 177 }, (_, i) => { const x = i * 10 - 80; return [x, base + Math.sin((x / long) * TAU + p) * a + Math.sin((x / (long * 0.47)) * TAU + q) * a * 0.3 - (x / W - 0.5) * 90] as const }))
    planes.push({ up: 20 + near * 170, side: k % 2 ? 40 : -40, pieces: [
      { d: crest + 'V1600H-80z', fill: { line: [0, base - a * 1.2, 0, base + 330], stops: [[0, solid(c, 1.45)], [0.28, solid(c, 0.75)], [1, solid(c, 0.04)]] } },
      { d: crest, stroke: { line: [0, 0, W, 0], stops: [[Math.max(0, lit - 0.3), c, 0], [lit, c, 3.6], [Math.min(1, lit + 0.3), c, 0]] }, width: 2 },
    ] })
  }
  return { focus: 1000, planes }
}
/** An alcove: one recess in the other, with the light falling in from the left, so the right side of each step catches it. Large areas, so the faintest of them. */
export function arches(n = 8): Scene {
  return { focus: 1090, planes: Array.from({ length: n }, (_, k) => {
    const s = k / (n - 1), half = Math.round(1080 * (1 - s) ** 1.12 + 105), x = Math.round(1130 + s * 80), y = Math.round(-190 + s * 560 + s * s * 60) + half, c = k === n - 1 ? C : k > n - 4 ? B : A
    return { up: -10 + 100 * s, pieces: [{ d: `M${x - half} 1500V${y}A${half} ${half} 0 0 1 ${x + half} ${y}V1500z`, sunk: k > 0, width: 1.6,
      fill: { own: true, line: [0, 0.1, 1, 0.5], stops: [[0, solid(c, 0.04 + s * 0.2)], [0.55, solid(c, 0.18 + s * 0.3)], [1, solid(c, 0.34 + s * 0.44)]] },
      stroke: { own: true, line: [0, 0.3, 1, 0.1], stops: [[0, c, 0], [0.5, c, 0.48], [1, c, 1.2 + s * 0.4]] } }] }
  }) }
}
/** Panes of glass. They overlap, so they are mostly the page's own raised colour with a tint, and the pure colour is only on their edges. */
export function prism(): Scene {
  const panes: [string, string, Fade['line'], number][] = [
    ['M-120 640L640 -160L980 -160L260 1160L-120 1160z', A, [0, 0, 1, 1], 0], ['M520 -160L1160 -160L1720 420L1720 760z', A, [1, 0, 0, 1], 0.2],
    ['M1720 250L1720 1160L900 1160z', A, [1, 1, 0, 0], 0.4], ['M-120 -160L420 -160L760 520L-120 900z', A, [0, 0, 1, 1], 0.55],
    ['M980 1160L1300 180L1720 40L1720 520z', C, [1, 0, 0, 1], 0.7], ['M120 1160L620 420L1180 1160z', B, [0.5, 0, 0.5, 1], 0.85],
    ['M1180 -160L1500 -160L1130 560L860 240z', A, [1, 0, 0, 1], 1],
  ]
  return { focus: 1150, planes: [{ up: 0, pieces: [glow(1250, 100, 1000, [[0, 'var(--up)', 2.5], [1, 'var(--up)', 0]])] }, ...panes.map(([d, c, line, near]): Plane => {
    const glass = mix(c, 30, 'var(--up)')
    return { up: 10 + 150 * near, pieces: [{ d, width: 1.6, fill: { own: true, line, stops: [[0, glass, 3.2], [0.45, glass, 1.1], [1, glass, 0.1]] }, stroke: { own: true, line, stops: [[0, c, 3.8], [0.5, c, 0.7], [1, c, 0]] } }] }
  })] }
}
/** Seeds of a sunflower, each a golden angle on from the last. Two arms make them swell; gathered in rings of one colour so there are few paths. */
export function spiral(bands = 9): Scene {
  const x = 1210, y = 330, golden = Math.PI * (3 - Math.sqrt(5)), d = Array.from({ length: bands * 2 }, () => '')
  for (let i = 4; i < 3000; i++) {
    const far = 26.5 * Math.sqrt(i), a = i * golden, arm = Math.sin(a * 2 - far / 105) * 0.5 + 0.5, big = (1.4 + 8.2 * Math.sin(Math.min(1, far / 1250) * Math.PI) ** 0.9) * (0.22 + arm * 0.9)
    d[Math.min(bands - 1, Math.floor((far / 1455) * bands)) * 2 + (arm > 0.5 ? 1 : 0)] += round(x + Math.cos(a) * far, y + Math.sin(a) * far, big)
  }
  return { focus: 1150, planes: [
    { up: 0, pieces: [glow(x, y, 760, [[0, B, 1.3], [1, B, 0]])] },
    { up: 0, turn: 26, about: [x, y], pieces: d.map((all, i) => { const far = Math.floor(i / 2) / (bands - 1); return { d: all, fill: solid(far < 0.2 ? C : far < 0.45 ? B : A, (i % 2 ? 1.9 : 1) * (1.2 - far * 0.75)) } }) },
  ] }
}
/** The lines of a map: where a made-up land of hills and hollows crosses each height, found square by square and joined up. */
export function contours(levels = 26): Scene {
  const r = dice(31), step = 10, left = -80, cols = 176, rows = 136
  const hills = Array.from({ length: 24 }, () => ({ x: r() * 1800 - 100, y: r() * 1300 - 100, wide: 130 + r() * 260, high: (r() < 0.35 ? -1 : 1) * (0.4 + r() * 0.8), long: 0.5 + r() }))
  const land = Array.from({ length: rows + 1 }, (_, j) => Array.from({ length: cols + 1 }, (_, i) => {
    const x = left + i * step, y = left + j * step
    return hills.reduce((sum, h) => sum + h.high * Math.exp(-(((x - h.x) * h.long) ** 2 + ((y - h.y) / h.long) ** 2) / (2 * h.wide ** 2)), Math.sin(x / 90 + y / 140) * 0.025)
  }))
  const low = Math.min(...land.flat()), high = Math.max(...land.flat()), thin: Piece[] = [], thick: Piece[] = []
  for (let k = 1; k < levels; k++) {
    const level = low + ((high - low) * k) / levels + 1e-6, at = new Map<number, [number, number]>(), next = new Map<number, number[]>()
    /** Where the line crosses the side of a square that starts at this corner and goes right or down. */
    const cross = (i: number, j: number, down: 0 | 1) => {
      const a = land[j][i], t = (level - a) / (land[j + down][i + 1 - down] - a), id = (j * (cols + 1) + i) * 2 + down
      at.set(id, [left + (i + (down ? 0 : t)) * step, left + (j + (down ? t : 0)) * step]); return id
    }
    const join = (a: number, b: number) => { next.set(a, [...(next.get(a) ?? []), b]); next.set(b, [...(next.get(b) ?? []), a]) }
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
      const a = land[j][i] > level, b = land[j][i + 1] > level, c = land[j + 1][i + 1] > level, d = land[j + 1][i] > level, on: number[] = []
      if (a !== b) on.push(cross(i, j, 0)); if (b !== c) on.push(cross(i + 1, j, 1)); if (c !== d) on.push(cross(i, j + 1, 0)); if (d !== a) on.push(cross(i, j, 1))
      for (let q = 0; q < on.length; q += 2) join(on[q], on[q + 1])
    }
    const walk = (from: number) => {
      const line = [at.get(from)!]
      for (let here = from, to = next.get(here)!.pop(); to !== undefined; here = to, to = next.get(here)!.pop()) { const back = next.get(to)!; back.splice(back.indexOf(here), 1); line.push(at.get(to)!) }
      return path(line)
    }
    // Lines that leave the field first, from their ends; what is left are closed loops.
    const ends = [...next].filter(([, to]) => to.length === 1).map(([id]) => id), d = [...ends, ...next.keys()].map(id => (next.get(id)!.length ? walk(id) : '')).join('')
    const s = k / levels, main = k % 5 === 0, c = s < 0.5 ? mix(B, s * 200, A) : mix(C, (s - 0.5) * 130, B)
    ;(main ? thick : thin).push({ d, stroke: solid(c, main ? 2.3 : 1.15), width: main ? 2 : 1.1 })
  }
  return { focus: 1250, planes: [{ up: 0, pieces: [glow(1300, 150, 900, [[0, B, 0.8], [1, B, 0]]), glow(150, 900, 800, [[0, A, 0.8], [1, A, 0]])] }, { up: 60, pieces: thin }, { up: 85, pieces: thick }] }
}
export const SCENES: Record<string, () => Scene> = { ridgelines, swell, arches, prism, spiral, contours }
const drawn = new Map<string, Scene>()
/** Drawn once, as the page and the chooser show the same. */
export function scene(kind: string): Scene | null {
  if (!drawn.has(kind) && SCENES[kind]) drawn.set(kind, SCENES[kind]())
  return drawn.get(kind) ?? null
}
/** The part of the field a window of this size shows: all of its width, or, when narrower, the height with the focus in the middle. */
export function view(focus: number, wide: number, high: number): { x: number; y: number; w: number; h: number } {
  const shape = wide / Math.max(1, high), w = Math.min(W, H * shape), h = Math.min(H, W / shape)
  return { x: Math.min(W - w, Math.max(0, w < W ? focus - w / 2 : 0)), y: (H - h) / 2, w, h }
}
/** Lists can be endless, so the shift slows down and stops at its full size. */
export const shift = (scrolled: number) => 1 - Math.exp(-Math.max(0, scrolled) / 1400)
