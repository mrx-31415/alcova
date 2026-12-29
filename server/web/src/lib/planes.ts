/** Backdrops with depth: planes behind each other, lit from one side, that shift a little as the page scrolls. Drawn on the field of backdrop.ts, from
 *  fixed seeds, in the theme's colours. Opposite colours turn grey where they mix, so a shape has one of them, and fades to nothing or the page's own. */
import { FIELD, dice, mix, round } from './backdrop'
import { curtain, type Light } from './lights'
import { full, type Tune } from './tune'
/** Where along the fade, the colour, and how much of it shows as a share of --lit, which is --deep at the strength set; without the last it is solid. */
export type Stop = [at: number, colour: string, see?: number]
/** Straight, from one point to another (in shares of the shape with `own`), or round. */
export type Fade = { stops: Stop[]; line?: [number, number, number, number]; own?: boolean; round?: [number, number, number] }
export type Piece = { d: string; fill?: string | Fade; stroke?: string | Fade; width?: number; sunk?: boolean }
/** How far it goes over a long scroll: up and sideways in pixels, or turning in degrees about a point of the field. */
export type Plane = { up: number; side?: number; turn?: number; about?: [number, number]; pieces: Piece[]; light?: Light & { colours: string[] } }
/** `focus` is the part a narrow screen shows: how far from the left. */
export type Scene = { focus: number; planes: Plane[] }

const { w: W, h: H } = FIELD, TAU = Math.PI * 2
const ACCENTS = ['var(--accent)', 'var(--accent2)', 'var(--accent3)']
type Set = Required<Tune>
const colours = (t: Set) => [0, 1, 2].map(i => ACCENTS[(i + t.colour - 1) % 3])
/** Drawing 0 has the numbers chosen by hand; the others get some within what looks good. */
const vary = (t: Set, salt: number) => { const r = dice(t.draw * 7919 + salt); return (hand: number, low: number, high: number) => { const v = low + r() * (high - low); return t.draw ? v : hand } }

const solid = (colour: string, much: number) => `color-mix(in oklab,${colour} min(100%,calc(var(--lit) * ${much.toFixed(2)})),var(--bg))`
const glow = (x: number, y: number, r: number, stops: Stop[]): Piece => ({ d: round(x, y, r), fill: { round: [x, y, r], stops } })
const path = (points: (readonly [number, number])[]) => 'M' + points.map(([x, y]) => `${+x.toFixed(1)} ${+y.toFixed(1)}`).join('L')

/** Long slopes with finer and finer breaks: halve every stretch and move its middle, less each time. */
function ridge(r: () => number, peaks: number): number[] {
  let v = Array.from({ length: peaks * 2 + 1 }, (_, i) => (i % 2 ? 0.62 + r() * 0.38 : r() * 0.4))
  for (let much = 0.2; v.length < 520; much /= 2) v = v.flatMap((y, i) => (i + 1 < v.length ? [y, (y + v[i + 1]) / 2 + (r() - 0.5) * much] : [y]))
  return v
}
export function ridgelines(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), n = t.amount, mx = Math.round(v0(1120, 760, 1330)), my = Math.round(v0(215, 150, 270)), mr = Math.round(v0(74, 42, 120))
  const planes: Plane[] = [
    { up: 0, pieces: [{ d: 'M-100 -100H1700V1200H-100z', fill: { line: [0, -100, 0, 1200], stops: [[0, solid(A, 0.15)], [0.5, solid(B, 0.7)], [1, solid(B, 0.5)]] } }] },
    { up: -45, pieces: [glow(mx, my, 560, [[0, C, 1.7], [0.4, C, 0.5], [1, C, 0]]), { d: round(mx, my, mr), fill: solid(C, 2.7) }] },
  ]
  for (let k = 0; k < n; k++) {
    const near = k / (n - 1), v = ridge(dice(210 + k * 7 + t.draw * 1009), Math.round(v0(3 + (k % 3), 2, 6))), base = 470 + 500 * near ** 1.1, tall = (260 - near * 40) * (t.shape / 100), much = 1.5 * (1 - near) ** 0.9 + 0.1
    // Far ones are pale with air, near ones dark, and mist lies at the foot of each.
    const foot = k < n - 1 ? much * 0.45 + 0.55 * (1 - near) : 0.02
    planes.push({ up: 10 + 130 * near ** 1.4, pieces: [{ d: path(v.map((y, i) => [-60 + (i / (v.length - 1)) * (W + 120), base - y * tall])) + 'V1500H-60z', fill: { line: [0, base - tall, 0, base + 130], stops: [[0, solid(A, much)], [1, solid(A, foot)]] } }] })
  }
  return { focus: mx - 60, planes }
}
export function swell(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), n = t.amount, gx = Math.round(v0(1250, 200, 1400)), odd = Math.round(v0(1, 0, n - 1))
  const tilt = v0(90, -200, 200), r = dice(9 + t.draw * 1009), planes: Plane[] = [{ up: 0, pieces: [glow(gx, 60, 900, [[0, B, 1.1], [1, B, 0]])] }]
  for (let k = 0; k < n; k++) {
    const near = k / (n - 1), base = 170 + 730 * near ** 1.08, a = (46 + near * 44) * (t.shape / 100), p = r() * TAU, q = r() * TAU, long = 820 + r() * 420, lit = 0.2 + r() * 0.6, c = k === odd ? B : A
    const crest = path(Array.from({ length: 177 }, (_, i) => { const x = i * 10 - 80; return [x, base + Math.sin((x / long) * TAU + p) * a + Math.sin((x / (long * 0.47)) * TAU + q) * a * 0.3 - (x / W - 0.5) * tilt] as const }))
    planes.push({ up: 20 + near * 170, side: k % 2 ? 40 : -40, pieces: [
      { d: crest + 'V1600H-80z', fill: { line: [0, base - a * 1.2, 0, base + 330], stops: [[0, solid(c, 1.45)], [0.28, solid(c, 0.75)], [1, solid(c, 0.04)]] } },
      { d: crest, stroke: { line: [0, 0, W, 0], stops: [[Math.max(0, lit - 0.3), c, 0], [lit, c, 3.6], [Math.min(1, lit + 0.3), c, 0]] }, width: 2 },
    ] })
  }
  return { focus: 1000, planes }
}
/** An alcove: one recess in the other, with the light falling in from the left, so the right side of each step catches it. Large areas, so the faintest of them. */
export function arches(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), n = t.amount, cx = v0(1130, 380, 1240), go = v0(80, -240, 240), top = v0(560, 380, 660), inner = v0(105, 60, 240), wide = v0(1080, 820, 1250)
  return { focus: Math.round(cx + go) - 120, planes: Array.from({ length: n }, (_, k) => {
    const s = k / (n - 1), half = Math.round(wide * (1 - s) ** ((1.12 * t.shape) / 100) + inner), x = Math.round(cx + s * go), y = Math.round(-190 + s * top + s * s * 60) + half, c = k === n - 1 ? C : k > n - 1 - Math.round(n * 3 / 8) ? B : A
    return { up: -10 + 100 * s, pieces: [{ d: `M${x - half} 1500V${y}A${half} ${half} 0 0 1 ${x + half} ${y}V1500z`, sunk: k > 0, width: 1.6,
      fill: { own: true, line: [0, 0.1, 1, 0.5], stops: [[0, solid(c, 0.04 + s * 0.2)], [0.55, solid(c, 0.18 + s * 0.3)], [1, solid(c, 0.34 + s * 0.44)]] },
      stroke: { own: true, line: [0, 0.3, 1, 0.1], stops: [[0, c, 0], [0.5, c, 0.48], [1, c, 1.2 + s * 0.4]] } }] }
  }) }
}
const arch = (x: number, half: number, top: number) => `M${x - half} 1500V${top + half}A${half} ${half} 0 0 1 ${x + half} ${top + half}V1500z`
/** Small and large stars where they can be seen, with lines between near ones if asked for. */
function starry(t: Set, stars: number, lines: boolean, seen: (p: { x: number; y: number }) => boolean = () => true): Plane {
  const [A] = colours(t), r = dice(23 + t.draw * 1009), many = Math.sqrt(stars / 100), cols = Math.round(13 * many), rows = Math.round(8 * many), reach = 150 / many
  const dots = Array.from({ length: cols * rows }, (_, i) => ({ x: Math.round(((i % cols) + r()) * (W / cols)), y: Math.round((Math.floor(i / cols) + r()) * (H / rows)), r: +(1.2 + r() * r() * 3).toFixed(1) })).filter(seen)
  // In four paths by how near.
  const near = ['', '', '', '']
  if (lines) dots.forEach((a, i) => dots.slice(i + 1).forEach(b => { const far = Math.hypot(a.x - b.x, a.y - b.y); if (far < reach) near[Math.min(3, Math.floor((1 - far / reach) * 4))] += `M${a.x} ${a.y}L${b.x} ${b.y}` }))
  const dust = Array.from({ length: Math.round(1.7 * stars) }, () => ({ x: r() * W, y: r() ** 1.3 * H, r: +(0.5 + r() * 0.9).toFixed(1) })).filter(seen)
  const all = (l: typeof dots) => l.map(p => round(p.x, p.y, p.r)).join('') || 'M0 0', air = (c: string, much: number) => mix(c, Math.min(100, Math.round(much * 1.3)), 'transparent')
  return { up: 12, pieces: [{ d: all(dust), fill: air('var(--ink)', 30) }, ...near.flatMap((d, i) => (d ? [{ d, stroke: air(A, 11 + i * 9), width: 1.1 }] : [])),
    { d: all(dots.filter(p => p.r > 2.6).map(p => ({ ...p, r: +(p.r * 3.2).toFixed(1) }))), fill: air(A, 9) }, { d: all(dots), fill: air(mix(A, 70, 'var(--ink)'), 62) }] }
}
const night = (share: number) => `color-mix(in oklab,var(--bg) ${share}%,var(--night))`
/** From inside the alcove, looking out at the stars. The sky is darkest at the top, with what is left of the day low down. */
export function window(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), x = Math.round(v0(960, 760, 1240)), half = Math.round(v0(640, 440, 680)), top = Math.round(v0(90, 70, 150)), steps = t.amount, dusk = 1.7 * v0(1, 0.3, 1.1)
  const rim = (m: number): Fade => ({ own: true, line: [0, 0.3, 1, 0.1], stops: [[0, B, m * 0.55], [0.5, B, m], [1, C, m * 1.25]] })
  const wall: Plane[] = [{ up: 0, pieces: [{ d: 'M-100 -100H1700V1200H-100z', fill: { line: [0, 0, W, 500], stops: [[0, solid(B, 0.28)], [1, solid(B, 0.55)]] } }] }]
  for (let i = 0; i < steps; i++) {
    const out = (steps - i) * Math.min(80, 420 / steps), s = i / steps
    wall.push({ up: 5 + i * 3, pieces: [{ d: arch(x, half + out, Math.round(top - out * 0.92)), sunk: true, width: 1.4, stroke: rim(0.7 + s * 1.1), fill: { own: true, line: [0, 0.1, 1, 0.4], stops: [[0, solid(B, 0.3 - s * 0.2)], [1, solid(B, 0.5 - s * 0.24)]] } }] })
  }
  wall.push({ up: 28, pieces: [{ d: arch(x, half, top), sunk: true, width: 2, stroke: rim(3), fill: { line: [0, top, 0, 1030], stops: [
    [0, night(78)], [0.45, night(92)], [0.72, solid(A, 0.15 + dusk * 0.35)], [0.9, solid(B, 0.2 + dusk * 0.6)], [1, solid(C, 0.12 + dusk * 0.85)]] } }] })
  // The stars are further away than the arch, so they move less with the page.
  return { focus: x, planes: [...wall, starry(t, t.shape, true, p => Math.abs(p.x - x) < half - 9 && (p.y > top + half || Math.hypot(p.x - x, p.y - top - half) < half - 9))] }
}
/** Northern lights over the whole sky, with nothing in front: the second colour at their foot, then the main one, then the third. */
export function aurora(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), high = v0(490, 550, 430), fold = +v0(1, 0.7, 1.25).toFixed(2), n = t.amount
  const curtains = Array.from({ length: n }, (_, k) => {
    const near = n > 1 ? k / (n - 1) : 1, seed = 703 + t.draw * 1009 + k * 17
    return curtain(seed, { foot: Math.round(high + (near - 0.5) * 240 * Math.min(1, (n - 1) / 2)), tall: 360 + 90 * near, tilt: t.draw || k > 1 ? Math.round((dice(seed + 1)() - 0.5) * 200) : [60, -70][k], fold, much: +((0.18 + 0.05 * near) * Math.min(1, Math.sqrt(3 / n))).toFixed(3) })
  })
  return { focus: 860, planes: [{ up: 0, pieces: [{ d: 'M-100 -100H1700V1200H-100z', fill: { line: [0, 0, 0, H], stops: [[0, night(78)], [0.45, 'var(--bg)'], [1, solid(B, 0.4)]] } }] },
    starry(t, 90, false), { up: 28, pieces: [], light: { rays: t.shape / 100, curtains, colours: [B, A, C] } }] }
}
/** The sun just up, with long clouds lit from below that drift slowly. A sky has its own colours, in touches.css: a theme's accents would turn it grey. */
export function sunrise(t: Set): Scene {
  const v0 = vary(t, 1), n = t.amount, x = Math.round(v0(1150, 620, 1280)), y = Math.round(v0(760, 640, 860)), tone = (name: string) => solid(`var(--sky-${name})`, 3.75), thick = t.shape / 100
  const clouds = Array.from({ length: n }, (_, k) => {
    const s = n > 1 ? k / (n - 1) : 0.5, r = dice(411 + t.draw * 1009 + k * 17), near = Math.sin(Math.PI * (0.25 + s * 0.6))
    return curtain(411 + t.draw * 1009 + k * 17, { foot: Math.round(300 + 500 * s + (t.draw ? (r() - 0.5) * 110 : 0)), tall: Math.round((110 + 30 * r()) * thick), tilt: Math.round((k % 2 ? -1 : 1) * (18 + r() * 24)), fold: 0.38, much: +((0.2 + 0.11 * near) * Math.min(1, Math.sqrt(5 / n))).toFixed(3) })
  })
  return { focus: x - 150, planes: [{ up: 0, pieces: [{ d: 'M-100 -100H1700V1200H-100z', fill: { line: [0, 0, 0, H], stops: [[0, tone('top')], [0.35, tone('high')], [0.62, tone('low')], [0.85, tone('foot')], [1, tone('ground')]] } }] },
    { up: 16, pieces: [glow(x, y, 820, [[0, 'var(--sky-sun)', 2.6], [0.35, 'var(--sky-sun)', 1.4], [1, 'var(--sky-sun)', 0]]), glow(x, y, 300, [[0, 'var(--sky-core)', 3.6], [0.35, 'var(--sky-core)', 2], [1, 'var(--sky-core)', 0]])] },
    { up: 28, pieces: [], light: { rays: 0, solid: true, curtains: clouds, colours: [0, 1, 2].map(i => `var(--cloud${((i + t.colour - 1) % 3) + 1})`) } }] }
}
/** Panes of glass. They overlap, so they are mostly the page's own raised colour with a tint, and the pure colour is only on their edges. */
export function prism(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1)
  const panes: [string, string, Fade['line'], number][] = [
    ['M-120 640L640 -160L980 -160L260 1160L-120 1160z', A, [0, 0, 1, 1], 0], ['M520 -160L1160 -160L1720 420L1720 760z', A, [1, 0, 0, 1], 0.2],
    ['M1720 250L1720 1160L900 1160z', A, [1, 1, 0, 0], 0.4], ['M-120 -160L420 -160L760 520L-120 900z', A, [0, 0, 1, 1], 0.55],
    ['M980 1160L1300 180L1720 40L1720 520z', C, [1, 0, 0, 1], 0.7], ['M120 1160L620 420L1180 1160z', B, [0.5, 0, 0.5, 1], 0.85],
    ['M1180 -160L1500 -160L1130 560L860 240z', A, [1, 0, 0, 1], 1],
  ]
  // Others are triangles that come in from the sides in turn. Each point keeps away from the earlier ones, and none is a sliver.
  if (t.draw || t.amount !== 7) {
    const r = dice(77 + t.draw * 1009), start = Math.floor(r() * 4), tips: [number, number][] = [], own = t.draw ? [] : panes.slice(0, t.amount)
    while (own.length < t.amount) {
      const k = own.length, side = (start + k * (k % 8 < 4 ? 1 : 3)) % 4, away = (x: number, y: number) => Math.min(9e9, ...tips.map(p => Math.hypot(p[0] - x, p[1] - y)))
      const [tx, ty] = Array.from({ length: 10 }, (): [number, number] => [(0.14 + r() * 0.72) * W, (0.16 + r() * 0.68) * H]).reduce((a, b) => (away(...b) > away(...a) ? b : a))
      const deep = [ty, W - tx, H - ty, tx][side] + 160, half = deep * (0.42 + r() * 0.4), lean = (r() - 0.5) * deep * 0.9
      const at = (off: number) => { const o = lean + off; return [`${Math.round(tx + o)} -160`, `${W + 160} ${Math.round(ty + o)}`, `${Math.round(tx + o)} ${H + 160}`, `-160 ${Math.round(ty + o)}`][side] }
      tips.push([tx, ty]); own.push([`M${at(-half)}L${at(half)}L${Math.round(tx)} ${Math.round(ty)}z`, k % 5 === 1 ? B : k % 5 === 3 ? C : A, ([[0.5, 1, 0.5, 0], [0, 0.5, 1, 0.5], [0.5, 0, 0.5, 1], [1, 0.5, 0, 0.5]] as const)[side].slice() as Fade['line'], k / Math.max(1, t.amount - 1)])
    }
    panes.splice(0, panes.length, ...own)
  }
  // Many panes lie over each other, so each gets thinner.
  const thin = Math.min(1, Math.sqrt(7 / t.amount))
  return { focus: 1150, planes: [{ up: 0, pieces: [glow(1250, 100, 1000, [[0, 'var(--up)', 2.5], [1, 'var(--up)', 0]])] }, ...panes.map(([d, c, line, near]): Plane => {
    const glass = mix(c, Math.min(100, 0.3 * t.shape), 'var(--up)')
    return { up: 10 + 150 * near, pieces: [{ d, width: 1.6, fill: { own: true, line, stops: [[0, glass, 3.2 * thin], [0.45, glass, 1.1 * thin], [1, glass, 0.1]] }, stroke: { own: true, line, stops: [[0, c, 3.8], [0.5, c, 0.7], [1, c, 0]] } }] }
  })] }
}
/** Seeds of a sunflower, each a golden angle on from the last. Two arms make them swell; gathered in rings of one colour so there are few paths. */
export function spiral(t: Set, bands = 9): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), x = Math.round(v0(1210, 250, 1400)), y = Math.round(v0(330, 120, 880)), way = v0(1, -1, 1) < 0 ? -1 : 1, reach = v0(1250, 900, 1450), golden = Math.PI * (3 - Math.sqrt(5)), d = Array.from({ length: bands * 2 }, () => '')
  for (let i = 4; i < 3000; i++) {
    const far = 26.5 * Math.sqrt(i), a = i * golden, arm = Math.sin(a * t.amount * way - (far / 105) * (t.shape / 100)) * 0.5 + 0.5, big = (1.4 + 8.2 * Math.sin(Math.min(1, far / reach) * Math.PI) ** 0.9) * (0.22 + arm * 0.9)
    d[Math.min(bands - 1, Math.floor((far / 1455) * bands)) * 2 + (arm > 0.5 ? 1 : 0)] += round(x + Math.cos(a) * far, y + Math.sin(a) * far, big)
  }
  return { focus: x - 60, planes: [
    { up: 0, pieces: [glow(x, y, 760, [[0, B, 1.3], [1, B, 0]])] },
    { up: 0, turn: 26, about: [x, y], pieces: d.map((all, i) => { const far = Math.floor(i / 2) / (bands - 1); return { d: all, fill: solid(far < 0.2 ? C : far < 0.45 ? B : A, (i % 2 ? 1.9 : 1) * (1.2 - far * 0.75)) } }) },
  ] }
}
/** The lines of a map: where a made-up land of hills and hollows crosses each height, found square by square and joined up. */
export function contours(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), levels = t.amount, gx = Math.round(v0(1300, 200, 1400))
  const r = dice(31 + t.draw * 1009), step = 10, left = -80, cols = 176, rows = 136
  const hills = Array.from({ length: 24 }, () => ({ x: r() * 1800 - 100, y: r() * 1300 - 100, wide: (130 + r() * 260) * t.shape / 100, high: (r() < 0.35 ? -1 : 1) * (0.4 + r() * 0.8), long: 0.5 + r() }))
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
  return { focus: 1250, planes: [{ up: 0, pieces: [glow(gx, 150, 900, [[0, B, 0.8], [1, B, 0]]), glow(t.draw ? W - gx : 150, 900, 800, [[0, A, 0.8], [1, A, 0]])] }, { up: 60, pieces: thin }, { up: 85, pieces: thick }] }
}
export const SCENES: Record<string, (t: Set) => Scene> = { aurora, sunrise, window, ridgelines, swell, arches, prism, spiral, contours }
const drawn = new Map<string, Scene>()
/** The last ones drawn are kept, as the page and the chooser show the same, and a slider goes back and forth. Strength and movement don't change the drawing. */
export function scene(kind: string, tune?: Tune): Scene | null {
  if (!SCENES[kind]) return null
  const t = full(kind, tune), key = [kind, t.draw, t.amount, t.shape, t.colour].join(), known = drawn.get(key) ?? SCENES[kind](t)
  drawn.delete(key); drawn.set(key, known)
  if (drawn.size > 40) drawn.delete(drawn.keys().next().value!)
  return known
}
/** The part of the field a window of this size shows: all of its width, or, when narrower, the height with the focus in the middle. */
export function view(focus: number, wide: number, high: number): { x: number; y: number; w: number; h: number } {
  const shape = wide / Math.max(1, high), w = Math.min(W, H * shape), h = Math.min(H, W / shape)
  return { x: Math.min(W - w, Math.max(0, w < W ? focus - w / 2 : 0)), y: (H - h) / 2, w, h }
}
/** Lists can be endless, so the shift slows down and stops at its full size. */
export const shift = (scrolled: number) => 1 - Math.exp(-Math.max(0, scrolled) / 1400)
