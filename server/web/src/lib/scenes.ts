/** Backdrops that show what a theme is named after. Each takes its colours from the theme, and what those can't give, such as the light of a lamp, from the
 *  variables of .behind in touches.css, which has them for dark and for light: `--back` is the furthest colour of a misty scene and `--front` the nearest. */
import { dice, round } from './backdrop'
import { curtain } from './lights'
import { ALL, H, TAU, W, air, back, colours, down, f, glow, path, solid, vary, type Fade, type P, type Piece, type Plane, type Scene, type Set, type Stop } from './pieces'
const line = (from: number, to: number, step: number, y: (x: number) => number): P[] => Array.from({ length: Math.ceil((to - from) / step) + 1 }, (_, i) => [from + i * step, y(from + i * step)] as const)
/** An old forest after John Bauer: tall straight stems behind each other, boulders under moss, and pale light far in between them. */
const depth = (near: number) => `color-mix(in oklab,var(--front) ${Math.round(Math.min(1, near) * 100)}%,var(--back))`
export function stems(t: Set): Scene {
  const [, B, C] = colours(t), v0 = vary(t, 1), lx = Math.round(v0(1010, 420, 1240)), mist = t.shape / 100, mossy = (near: number, much: number) => `color-mix(in oklab,${B} ${much}%,${depth(near)})`, planes: Plane[] = [back([[0, depth(0.42)], [0.5, 'var(--back)'], [1, depth(0.3)]]), { up: 6, pieces: [glow(lx, 560, 640, [[0, 'var(--gleam)', 3.4], [0.35, 'var(--gleam)', 1.6], [1, 'var(--gleam)', 0]])] }]
  for (let k = 0; k < 6; k++) {
    const near = k / 5, r = dice(401 + k * 31 + t.draw * 1009), many = Math.max(2, Math.round(([19, 14, 10, 7, 5, 3][k] * t.amount) / 6)), wide = 13 + 125 * near ** 1.7, floor = 690 + 300 * near ** 1.15, tone = 0.1 + 0.9 * near ** 0.9, gap = (W + 300) / many, pieces: Piece[] = []
    let trunks = '', twigs = '', bark = '', moss = ''
    for (let i = 0; i < many; i++) {
      let x = -150 + (i + 0.2 + r() * 0.6) * gap; const w = wide * (0.7 + r() * 0.65), lean = (r() - 0.5) * 36 * (0.4 + near), p = r() * TAU
      // The nearest stay clear of the light.
      if (near > 0.55 && Math.abs(x - lx) < 190 + w) x += x < lx ? -210 : 210
      const foot = floor + 26 * near + 14, at = (y: number) => { const s = (y + 120) / (foot + 120); return { m: x + lean * (1 - s) + Math.sin(y / 210 + p) * w * 0.05, h: (w / 2) * (0.72 + 0.28 * s + 0.95 * Math.max(0, (s - 0.84) / 0.16) ** 2.6) } }
      const ys = Array.from({ length: 34 }, (_, j) => -120 + (j / 33) * (foot + 120)), wob = (y: number, s: number) => Math.sin(y / 47 + p * s) * w * 0.022
      trunks += path([...ys.map(y => [at(y).m - at(y).h + wob(y, 2), y] as const), ...[...ys].reverse().map(y => [at(y).m + at(y).h + wob(y, 3), y] as const)]) + 'z'
      if (k > 1) for (let b = 0; b < 3; b++) { const o = 0.12 + r() * 0.7, y0 = 40 + r() * floor * 0.45, long = floor * (0.12 + r() * 0.34), q = at(y0), z = at(y0 + long); bark += `M${(q.m - q.h + o * q.h * 2).toFixed(1)} ${y0.toFixed(1)}L${(z.m - z.h + o * z.h * 2).toFixed(1)} ${(y0 + long).toFixed(1)}` }
      // Dead twigs that hang, and a few boughs of spruce high up.
      if (k > 0) for (let b = 0; b < 3; b++) { const y = 40 + r() * floor * 0.5, side = r() < 0.5 ? -1 : 1, q = at(y), long = (34 + r() * 60) * (0.55 + near * 0.9), x0 = q.m + side * q.h * 0.8, th = 1.4 + 4.4 * near
        twigs += `M${x0.toFixed(1)} ${(y - th).toFixed(1)}q${(side * long * 0.6).toFixed(1)} ${(long * 0.08).toFixed(1)} ${(side * long).toFixed(1)} ${(long * 0.5).toFixed(1)}q${(-side * long * 0.45).toFixed(1)} ${(-long * 0.3).toFixed(1)} ${(-side * long).toFixed(1)} ${(-long * 0.5 + th * 2.4).toFixed(1)}z` }
    }
    // The ground: low humps, with boulders on it.
    const a = 16 + 18 * near, p = r() * TAU, ground = line(-100, 1700, 20, x => floor + Math.sin(x / (170 + 120 * near) + p) * a + Math.sin(x / 71 + p * 2) * a * 0.25)
    const stones = Array.from({ length: 5 }, () => { const x = -60 + r() * 1720, b = (26 + r() * 44) * (0.5 + 1.5 * near), y = floor + a * 0.9 + 12; return { x, b, y } }).filter(s => near < 0.55 || Math.abs(s.x - lx) > 170 + s.b)
    for (const s of stones) moss += `M${(s.x - s.b).toFixed(0)} ${(s.y + 20).toFixed(0)}C${(s.x - s.b * 1.05).toFixed(0)} ${(s.y - s.b * 0.75).toFixed(0)} ${(s.x - s.b * 0.35).toFixed(0)} ${(s.y - s.b * 1.02).toFixed(0)} ${(s.x + s.b * 0.1).toFixed(0)} ${(s.y - s.b * 0.95).toFixed(0)}C${(s.x + s.b * 0.8).toFixed(0)} ${(s.y - s.b * 0.8).toFixed(0)} ${(s.x + s.b * 1.1).toFixed(0)} ${(s.y - s.b * 0.3).toFixed(0)} ${(s.x + s.b * 1.05).toFixed(0)} ${(s.y + 20).toFixed(0)}z`
    const bodies: Fade = { line: [0, 0, 0, floor + 40], stops: [[0, depth(Math.min(1, tone + 0.06))], [0.6, depth(tone)], [1, depth(tone * 0.8)]] }
    pieces.push({ d: trunks, fill: bodies })
    if (twigs) pieces.push({ d: twigs, fill: depth(tone) })
    if (bark) pieces.push({ d: bark, stroke: air('var(--back)', 16), width: 1 + 1.6 * near })
    pieces.push({ d: moss, fill: { line: [0, floor - 90 * (0.4 + near), 0, floor + 40], stops: [[0, mossy(tone * 0.62, 10)], [1, depth(tone)]] } }, { d: path(ground) + 'V1300H-100z', fill: { line: [0, floor - a, 0, floor + 210], stops: [[0, mossy(tone * 0.72, 8)], [1, depth(Math.min(1, tone + 0.12))]] } })
    // Small white flowers, as in his pictures.
    if (k === 3 || k === 4) { let f = ''; for (let i = 0; i < 26; i++) { const x = -60 + r() * 1720, y = floor + 26 + r() * 70 * near; f += round(x, y, 1.6 + r() * 2.4 * near) } pieces.push({ d: f, fill: air(k === 3 ? 'var(--gleam)' : C, 75) }) }
    // Mist over all but the nearest. The far ones share a plane, as each is another layer as large as the screen.
    if (k < 4) pieces.push({ d: `M-100 ${Math.round(floor - 330)}H1700V${Math.round(floor + 60)}H-100z`, fill: down(floor - 330, floor + 60, [[0, 'var(--back)', 0], [0.75, 'var(--back)', mist * (1.5 - near * 1.3)], [1, 'var(--back)', 0]]) })
    if (k === 1 || k === 3) planes[planes.length - 1].pieces.push(...pieces); else planes.push({ up: 6 + 95 * near ** 1.4, pieces })
  }
  return { focus: lx - 20, planes }
}
/** A row of arches by the sea, with a low moon or sun beyond. */
export function arcade(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), gap = 1650 / t.amount, h = Math.min(290, gap * 0.436), mx = Math.round(v0(1090, 520, 1180)), my = Math.round(v0(400, 330, 520)), sun = 1.18 * t.shape, sea = 640, r = dice(53 + t.draw * 1009)
  let glints = ''; for (let i = 0; i < 46; i++) { const s = i / 45, y = sea + 8 + s ** 1.4 * 300, w = 18 + r() * 60 * (0.4 + s), x = mx + (r() - 0.5) * (50 + 170 * s); glints += `M${(x - w).toFixed(0)} ${y.toFixed(0)}Q${x.toFixed(0)} ${(y - 2.5).toFixed(1)} ${(x + w).toFixed(0)} ${y.toFixed(0)}Q${x.toFixed(0)} ${(y + 2.5).toFixed(1)} ${(x - w).toFixed(0)} ${y.toFixed(0)}` }
  const hole = (x: number, h: number, top: number, floor: number) => `M${x - h} ${floor}V${top + h}A${h} ${h} 0 0 1 ${x + h} ${top + h}V${floor}z`, xs = Array.from({ length: 2 * t.amount + 1 }, (_, i) => mx + (i - t.amount) * gap), wall = (half: number, top: number, floor: number) => 'M-300 -300V1500H2000V-300z' + xs.map(x => hole(x, half, top, floor)).join('')
  return { focus: mx, planes: [
    back([[0, solid(A, 0.9)], [0.34, solid(A, 1.7)], [0.62, solid(C, 2.5)], [0.64, solid(C, 2.5)]]),
    { up: 6, pieces: [glow(mx, my + 60, 620, [[0, C, 2.4], [0.4, C, 0.8], [1, C, 0]]), { d: round(mx, my, sun), fill: { line: [0, my - sun, 0, my + sun], stops: [[0, solid(C, 4)], [1, solid(C, 3.4)]] } }] },
    { up: 10, pieces: [{ d: path(line(-100, 880, 20, x => sea - Math.max(0, 74 * Math.sin((x + 160) / 330) + 14 * Math.sin(x / 60)))) + `V${sea}H-100z`, fill: solid(A, 1.7) }, { d: path(line(1240, 1700, 20, x => sea - Math.max(0, 110 * Math.sin((x - 1240) / 330) + 9 * Math.sin(x / 40)))) + `V${sea}H1240z`, fill: solid(A, 1.45) }] },
    { up: 12, pieces: [{ d: `M-100 ${sea}H1700V1300H-100z`, fill: { line: [0, sea, 0, 1000], stops: [[0, solid(A, 1.75)], [0.5, solid(A, 1.1)], [1, solid(A, 0.6)]] } }, { d: glints, fill: air(C, 80) }] },
    { up: 40, pieces: [{ d: wall(h * 0.925, 96, 900), holes: true, fill: { line: [0, 100, 0, 1000], stops: [[0, solid(C, 1.9)], [0.6, solid(A, 1.3)], [1, solid(A, 0.9)]] } }] },
    { up: 46, pieces: [{ d: wall(h, 64, 930), holes: true, sunk: true, width: 1.6, stroke: { line: [0, 60, 0, 900], stops: [[0, C, 2.4], [1, C, 0.6]] }, fill: { line: [0, -100, 0, 1050], stops: [[0, solid(B, 0.12)], [0.5, solid(A, 0.42)], [1, solid(A, 0.2)]] } }] },
  ] }
}
/** Fine lines side by side that twist like a ribbon. */
export function threads(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), spin = t.shape / 100, planes: Plane[] = [{ up: 0, pieces: [glow(1220, 240, 820, [[0, A, 1], [1, A, 0]]), glow(260, 860, 760, [[0, B, 0.8], [1, B, 0]])] }]
  for (const [k, w] of [{ y: v0(330, 200, 420), tilt: v0(-210, -260, 260), wide: 210, p: v0(0.4, 0, TAU), a: A, b: B }, { y: v0(720, 600, 820), tilt: v0(170, -260, 260), wide: 250, p: v0(2.5, 0, TAU), a: B, b: C }].entries()) {
    const n = t.amount, pieces: Piece[] = []
    for (let i = 0; i < n; i++) {
      const s = i / (n - 1), o = s - 0.5
      const at = line(-80, 1680, 20, x => { const u = x / W; return w.y + (u - 0.5) * w.tilt + Math.sin(u * 5.1 + w.p) * 120 + o * w.wide * 2 * Math.cos(u * 6.2 * spin + w.p * 2 + o * 0.9) + Math.sin(u * 9 + s * 2.4) * 26 })
      pieces.push({ d: path(at), width: 1.3, stroke: { line: [-80, 0, 1680, 0], stops: [[0, w.a, 0.5], [0.35, w.a, 1.3 + 1.5 * s], [0.72, w.b, 2.9 - 1.4 * s], [1, w.b, 0.5]] } })
    }
    planes.push({ up: 24 + k * 60, side: k ? -30 : 30, pieces })
  }
  return { focus: 1100, planes }
}
/** Dunes in low sun: each has a lit side and one in the shade, along a winding edge. */
export function dunes(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), sx = Math.round(v0(1080, 380, 1250)), sy = Math.round(v0(330, 250, 400)), high = t.shape / 100, planes: Plane[] = [back([[0, solid(B, 0.75)], [0.34, solid(A, 0.35)], [0.6, solid(A, 1)], [1, solid(A, 1)]]), { up: 8, pieces: [glow(sx, sy, 560, [[0, A, 2.6], [0.4, A, 0.9], [1, A, 0]]), { d: round(sx, sy, 62), fill: solid(A, 3.6) }] }]
  const ours = [{ y: 520, x: 420, h: 110, w: 900 }, { y: 600, x: 1290, h: 150, w: 820 }, { y: 730, x: 640, h: 170, w: 1000 }, { y: 900, x: 1380, h: 210, w: 1050 }, { y: 1030, x: 260, h: 190, w: 1000 }], n = t.amount, r = dice(61 + t.draw * 1009)
  const list = (t.draw || n !== 5 ? Array.from({ length: n }, (_, k) => { const s = k / (n - 1); return { y: 520 + 510 * s, x: (k % 2 ? 1050 : 150) + r() * 400, h: 110 + 90 * s, w: 850 + r() * 200 } }) : ours).map(d => ({ ...d, h: d.h * high }))
  list.forEach((d, k) => {
    const near = k / (list.length - 1), top = (x: number) => { const u = (x - d.x) / d.w; return d.y + 40 - (d.h + 40) * Math.exp(-u * u * (u < 0 ? 5 : 9)) + Math.sin(x / 260 + k * 2) * 12 }
    const edge = Array.from({ length: 40 }, (_, i) => { const s = i / 39; return [d.x + Math.sin(s * 4.6 + k) * 120 * s + s * 150 * (k % 2 ? -1 : 1), top(d.x) + s * (420 + 80 * near)] as const })
    const crest = line(-100, 1700, 20, top)
    planes.push({ up: 14 + 120 * near, pieces: [
      { d: path(crest) + 'V1500H-100z', fill: { line: [0, d.y - d.h, 0, d.y + 260], stops: [[0, solid(A, 2 - near * 0.8)], [0.5, solid(A, 1.1 - near * 0.4)], [1, solid(A, 0.55 - near * 0.3)]] } },
      { d: path([...edge, [k % 2 ? -100 : 1700, 1500], ...(k % 2 ? crest.filter(p => p[0] < d.x) : crest.filter(p => p[0] > d.x).reverse())]) + 'z', fill: { line: [0, d.y - d.h, 0, d.y + 280], stops: [[0, C, 1.35 - near * 0.4], [0.45, C, 0.55], [1, C, 0]] } },
      { d: path(crest), width: 1.4, stroke: { line: [d.x - 620, 0, d.x + 620, 0], stops: [[0, A, 0], [0.5, A, 3.6], [1, A, 0]] } },
    ] })
  })
  return { focus: sx - 40, planes }
}
/** Embers: slow flames low down, as the northern lights are drawn, and sparks that rise from them. */
export function embers(t: Set): Scene {
  const [A, , C] = colours(t), r = dice(97 + t.draw * 1009), tall = t.shape / 100
  const all = Array.from({ length: t.amount * 10 }, () => { const s = r() ** 1.7; return { x: r() * W + Math.sin(s * 8) * 40, y: 1000 - s * 1000, r: (0.8 + r() * r() * 4.6) * (1 - s * 0.45), hot: r() } }), some = (f: (p: typeof all[0]) => boolean, big = 1) => all.filter(f).map(p => round(+p.x.toFixed(1), +p.y.toFixed(1), +(p.r * big).toFixed(1))).join('')
  return { focus: 1000, planes: [back([[0, 'var(--bg)'], [0.45, solid(A, 0.3)], [1, solid(A, 1.7)]]), { up: 6, pieces: [glow(1050, 1120, 820, [[0, C, 2.8], [0.5, A, 1.3], [1, A, 0]])] },
    { up: 20, pieces: [], light: { rays: 0.12, solid: 'day', curtains: [curtain(311 + t.draw * 1009, { foot: 1000, tall: Math.round(560 * tall), tilt: 50, fold: 0.9, much: 0.2 }), curtain(347 + t.draw * 1009, { foot: 1060, tall: Math.round(420 * tall), tilt: -60, fold: 1.1, much: 0.26 })], colours: [C, A, A] } },
    { up: 90, pieces: [{ d: some(p => p.r > 2.4, 3.4), fill: air(A, 13) }, { d: some(p => p.hot < 0.6), fill: air(A, 78) }] }, { up: 150, pieces: [{ d: some(p => p.hot >= 0.6), fill: air(C, 85) }] }] }
}
/** Polished marble, with veins that branch, and gold in some. */
export function marble(t: Set): Scene {
  const [A, B, C] = colours(t), r = dice(88 + t.draw * 1009), lean = vary(t, 1)(1, -1, 1) < 0, soft: string[] = ['', ''], thin: string[] = ['', '', '']
  const vein = (a: P, b: P, w: number, rough: number, level: number, gold: boolean) => {
    let p: P[] = [a, b]
    for (let much = rough; p.length < 130; much *= 0.56) p = p.flatMap((q, i): P[] => { if (!i) return [q]; const o = p[i - 1]; return [[(q[0] + o[0]) / 2 + (r() - 0.5) * much, (q[1] + o[1]) / 2 + (r() - 0.5) * much], q] })
    const wide = (k: number) => { let s = r() * 9; return p.map((_, i) => { s += (r() - 0.5) * 0.9; return k * w * (0.35 + 0.65 * Math.abs(Math.sin(s + i * 0.07))) * Math.sin(Math.PI * Math.min(0.96, 0.08 + i / p.length)) ** 0.6 }) }
    const body = (h: number[], each = 1) => { const kept = p.map((q, i) => [q, h[i], i] as const).filter(([, , i]) => i % each === 0 || i === p.length - 1); return path([...kept.map(([q, o]) => [q[0] + o * 0.4, q[1] - o] as const), ...kept.map(([q, o]) => [q[0] - o * 0.4, q[1] + o] as const).reverse()]) + 'z' }
    if (!level) { soft[0] += body(wide(15), 3); soft[1] += body(wide(6), 3) }
    thin[gold ? 2 : level ? 1 : 0] += body(wide(1), level + 1)
    if (level < 2) for (let i = 0; i < 4 - level; i++) { const q = p[Math.floor((0.1 + 0.75 * r()) * p.length)], long = 170 + r() * 380, an = Math.atan2(b[1] - a[1], b[0] - a[0]) + (r() < 0.5 ? -1 : 1) * (0.35 + r() * 0.7); vein(q, [q[0] + Math.cos(an) * long, q[1] + Math.sin(an) * long], w * 0.45, rough * 0.35, level + 1, r() < 0.22) }
  }
  const ours = [[[-120, 250], [980, -120], 2.6, false], [[-120, 700], [1720, 60], 3.8, false], [[260, 1120], [1720, 420], 3.2, true], [[760, 1120], [1720, 700], 2.6, false], [[-120, 1010], [560, 640], 2.2, false]] as [P, P, number, boolean][]
  for (let i = 0; i < t.amount; i++) { const y = 1150 - (i * 1500) / t.amount + r() * 160, [a, b, w, g] = t.draw || t.amount !== 5 ? ([[-120, y], [1720, y - 380 - r() * 260], 2 + r() * 1.8, i % 3 === 1] as (typeof ours)[number]) : ours[i], flip = (p: P): P => (lean ? [W - p[0], p[1]] : p); vein(flip(a), flip(b), w, 210 * (t.shape / 100), 0, g) }
  return { focus: 1050, planes: [{ up: 0, pieces: [{ d: ALL, fill: { line: [0, 0, W, H], stops: [[0, solid(A, 0.3)], [0.4, 'var(--bg)'], [0.75, solid(A, 0.42)], [1, solid(B, 0.2)]] } }, glow(1150, 330, 620, [[0, A, 0.9], [1, A, 0]]), glow(350, 800, 560, [[0, 'var(--ink)', 0.3], [1, 'var(--ink)', 0]])] },
    { up: 10, pieces: [{ d: soft[0], fill: air(A, 5) }, { d: soft[1], fill: air('var(--ink)', 5) }] }, { up: 22, pieces: [{ d: thin[1], fill: air('var(--ink)', 24) }, { d: thin[0], fill: air('var(--ink)', 36) }, { d: thin[2], fill: air(C, 88) }] }] }
}
/** The dark seas of the moon as they lie on its near side: across, down, half as wide and high, in shares of its radius. */
const SEAS = [[-0.3, -0.42, 0.3, 0.26], [0.2, -0.38, 0.18, 0.17], [0.36, -0.1, 0.23, 0.18], [0.69, -0.3, 0.09, 0.12], [0.62, 0.12, 0.12, 0.2], [0.42, 0.24, 0.1, 0.1], [-0.6, -0.08, 0.24, 0.42], [-0.36, 0.06, 0.22, 0.16], [-0.53, 0.43, 0.1, 0.11], [-0.18, 0.38, 0.21, 0.16], [0.02, -0.76, 0.34, 0.05]]
/** The phases of the moon along an arc, always with the same face, as it is. */
export function moons(t: Set): Scene {
  const [A] = colours(t), N = t.amount + 2, big = t.shape / 100, bow = vary(t, 1)(545, 300, 640), r = dice(19 + t.draw * 1009), halo: Piece[] = [], discs: Piece[] = [], limb: Piece[] = [], dark: Piece[] = []; let seas = '', deep = '', bright = '', rays = '', pits = '', rims = ''
  const wob = SEAS.map(() => Array.from({ length: 4 }, () => r() * TAU)), marks = Array.from({ length: 34 }, () => { const q = Math.sqrt(r()) * 0.9, a = r() * TAU; return [Math.cos(a) * q, Math.abs(Math.sin(a) * q) * (r() < 0.75 ? 1 : -1), 0.012 + r() ** 3 * 0.045] })
  for (let i = 1; i < N - 1; i++) {
    const s = i / (N - 1), a = Math.PI * (1.12 - 1.24 * s), x = Math.round(800 + Math.cos(a) * 740), y = Math.round(880 - Math.sin(a) * bow), R = (44 + 74 * Math.sin(Math.PI * s) ** 2) * big * Math.min(1, 8 / N + 0.12), p = s * 2 - 1
    halo.push(glow(x, y, R * 3, [[0, 'var(--moonlit)', 1.3], [0.33, 'var(--moonlit)', 1], [0.4, A, 0.62], [0.5, A, 0.33], [0.64, A, 0.13], [0.82, A, 0.035], [1, A, 0]].map(([at, c, much]) => [at, c, (much as number) * (1 - Math.abs(p) * 0.75)] as Stop)))
    discs.push({ d: round(x, y, R), fill: { line: [x - R, y - R, x + R, y + R], stops: [[0, 'var(--moonlit)'], [1, 'var(--moonlow)']] } })
    SEAS.forEach(([u, v, w, h], k) => { const blob = (m: number) => path(Array.from({ length: 37 }, (_, j) => { const b = (j / 36) * TAU, n = m * (1 + 0.13 * Math.sin(b * 3 + wob[k][0]) + 0.09 * Math.sin(b * 5 + wob[k][1]) + 0.05 * Math.sin(b * 9 + wob[k][2])); let px = u + Math.cos(b) * w * n, py = v + Math.sin(b) * h * n; const far = Math.hypot(px, py); if (far > 0.97) { px *= 0.97 / far; py *= 0.97 / far } return [x + px * R, y + py * R] as const })) + 'z'; seas += blob(1); deep += blob(0.66) })
    for (const [u, v, c] of marks) { pits += round(x + u * R, y + v * R, c * R); rims += round(x + (u - c * 0.25) * R, y + (v - c * 0.25) * R, c * R * 0.72) }
    // Young craters, with bright dust thrown far around them.
    for (const [u, v, c, long] of [[-0.1, 0.7, 0.035, 0.62], [-0.32, -0.13, 0.03, 0.17], [-0.6, -0.12, 0.02, 0.12]]) { bright += round(x + u * R, y + v * R, c * R); const q = dice(5); for (let j = 0; j < 11; j++) { const b = q() * TAU, l = long * (0.4 + q() * 0.6); let ex = u + Math.cos(b) * l, ey = v + Math.sin(b) * l; const far = Math.hypot(ex, ey); if (far > 0.95) { ex *= 0.95 / far; ey *= 0.95 / far } const o = c * 0.45; rays += `M${f(x + (u - Math.sin(b) * o) * R)} ${f(y + (v + Math.cos(b) * o) * R)}L${f(x + ex * R)} ${f(y + ey * R)}L${f(x + (u + Math.sin(b) * o) * R)} ${f(y + (v - Math.cos(b) * o) * R)}z` } }
    limb.push({ d: round(x, y, R), fill: { round: [x, y, R], stops: [[0, 'var(--moonlow)', 0], [0.72, 'var(--moonlow)', 0.2], [0.92, 'var(--moonlow)', 1.4], [1, 'var(--moonlow)', 2.6]] } })
    if (p) { const side = p < 0 ? 0 : 1, to = p < 0 ? -Math.cos(Math.PI * p) : Math.cos(Math.PI * p), Q = R + 1.8
      // The edge of the night is soft: a few shadows, each a little further.
      for (const [step, see] of [[0.09, 26], [0.055, 34], [0.02, 48], [-0.02, 66], [-0.07, 88]]) { const e = Math.max(-0.995, Math.min(0.995, to + (side ? -step : step))); dark.push({ d: `M${x} ${f(y - Q)}A${f(Q)} ${f(Q)} 0 0 ${side} ${x} ${f(y + Q)}A${f(Math.abs(e) * Q)} ${f(Q)} 0 0 ${e > 0 ? 0 : 1} ${x} ${f(y - Q)}z`, fill: air('var(--moonnight)', see) }) } }
  }
  const stars = [0, 1].map(k => Array.from({ length: k ? 26 : 190 }, () => round(+(r() * W).toFixed(0), +(r() * H).toFixed(0), +(k ? 1.3 + r() * 0.7 : 0.4 + r() * 0.7).toFixed(1))).join(''))
  return { focus: 800, planes: [back([[0, 'var(--bg)'], [0.45, 'var(--bg)'], [1, solid(A, 0.4)]]), { up: 6, pieces: [{ d: stars[0], fill: 'var(--starfar)' }, { d: stars[1], fill: 'var(--starnear)' }] },
    { up: 30, pieces: [...halo, ...discs, { d: seas, fill: 'var(--moonsea)' }, { d: deep, fill: 'var(--moonsea)' }, { d: rays, fill: air('var(--moonlit)', 30) }, { d: pits, fill: 'var(--moonsea)' }, { d: rims, fill: air('var(--moonlit)', 42) }, { d: bright, fill: 'var(--moonlit)' }, ...limb, ...dark] }] }
}
/** Planets with bands, seas of craters and rings, in the light of their sun. */
export function planets(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), x = Math.round(v0(1130, 480, 1200)), y = Math.round(v0(400, 320, 560)), lean = v0(-0.3, -0.45, 0.45), on = (a: number) => (t.draw ? a + v0(0, -0.7, 0.7) : a), size = t.shape / 100, shade = 'var(--shade)'
  const at = (R: number, a: number): P => { const u = Math.cos(a) * R, v = Math.sin(a) * R * 0.34; return [x + u * Math.cos(lean) - v * Math.sin(lean), y + u * Math.sin(lean) + v * Math.cos(lean)] }
  /** A strip of a ball between two latitudes, seen a little from above. */
  const belt = (px: number, py: number, R: number, a: number, b: number, tilt: number) => { const c = Math.cos(tilt), s = Math.sin(tilt), deg = f((tilt * 180) / Math.PI), pt = (lat: number, side: number) => { const u = side * R * Math.cos(lat), v = R * Math.sin(lat); return `${f(px + u * c - v * s)} ${f(py + u * s + v * c)}` }, el = (lat: number) => `${f(R * Math.cos(lat))} ${f(R * Math.cos(lat) * 0.2)} ${deg}`
    return `M${pt(a, -1)}A${el(a)} 0 0 ${pt(a, 1)}A${f(R)} ${f(R)} 0 0 1 ${pt(b, 1)}A${el(b)} 0 1 ${pt(b, -1)}A${f(R)} ${f(R)} 0 0 1 ${pt(a, -1)}z` }
  const planet = (px: number, py: number, R: number, main: string, other: string, kind: 'bands' | 'craters' | 'ice', seed: number, ring = false): Piece[] => {
    const r = dice(seed), away = Math.atan2(y - py, x - px), lx = px + Math.cos(away) * R * 0.75, ly = py + Math.sin(away) * R * 0.75, tilt = -0.35 + r() * 0.25, out: Piece[] = [glow(px, py, R * 1.5, [[0, main, 1.8], [0.62, main, 1.3], [1, main, 0]])]
    const loop = (q: number, front: boolean) => { const c = Math.cos(tilt), s = Math.sin(tilt); return Array.from({ length: 41 }, (_, i) => { const a = (front ? 0 : Math.PI) + (i / 40) * Math.PI, u = Math.cos(a) * R * q, v = Math.sin(a) * R * q * 0.26; return [px + u * c - v * s, py + u * s + v * c] as const }) }
    const rings = (front: boolean): Piece[] => ring ? ([[1.45, 1.72, 70], [1.77, 2.06, 48], [2.12, 2.22, 26]] as const).map(([i, o, see]) => ({ d: path([...loop(i, front), ...loop(o, front).reverse()]) + 'z', fill: air(other, see) })) : []
    out.push(...rings(false), { d: round(px, py, R), fill: solid(main, 3.3) })
    if (kind === 'bands') { let lat = -1.4; for (let i = 0; lat < 1.35; i++) { const to = Math.min(1.4, lat + 0.12 + r() * 0.26); if (i % 2) out.push({ d: belt(px, py, R, lat, to, tilt), fill: air(i % 4 === 1 ? other : 'var(--pale)', 26 + r() * 30) }); lat = to } }
    if (kind === 'ice') out.push({ d: belt(px, py, R, -1.5, -1.02, tilt), fill: air('var(--pale)', 75) }, { d: belt(px, py, R, -0.42, -0.2, tilt), fill: air('var(--pale)', 24) }, { d: belt(px, py, R, 0.18, 0.3, tilt), fill: air(other, 32) }, { d: belt(px, py, R, 1.12, 1.5, tilt), fill: air('var(--pale)', 58) })
    if (kind === 'craters') { let a = '', b = ''; for (let i = 0; i < 13; i++) { const q = Math.sqrt(r()) * R * 0.8, an = r() * TAU, cr = R * (0.05 + r() * 0.13), cx = px + Math.cos(an) * q, cy = py + Math.sin(an) * q; a += round(+f(cx), +f(cy), +f(cr)); b += round(+f(cx - Math.cos(away) * cr * 0.22), +f(cy - Math.sin(away) * cr * 0.22), +f(cr * 0.8)) } out.push({ d: a, fill: air(shade, 34) }, { d: b, fill: air(main, 55) }) }
    // Night on the side away from the sun, with a soft edge, and a thin line of light on the other.
    out.push({ d: round(px, py, R), fill: { round: [lx, ly, R * 1.95], stops: [[0, `color-mix(in oklab,${shade} 0%,transparent)`], [0.42, air(shade, 6)], [0.68, air(shade, 58)], [0.9, air(shade, 90)], [1, air(shade, 94)]] }, width: 1.6, stroke: { line: [px + Math.cos(away) * R, py + Math.sin(away) * R, px - Math.cos(away) * R * 0.4, py - Math.sin(away) * R * 0.4], stops: [[0, 'var(--pale)'], [0.6, air(main, 40)], [1, air(main, 0)]] } }, ...rings(true))
    return out
  }
  const Rs = [215, 330, 470, 640, 850, 1100].slice(0, t.amount), arcs = (from: number, to: number) => Rs.map((R): Piece => ({ d: path(Array.from({ length: 81 }, (_, i) => at(R, from + ((to - from) * i) / 80))), width: 1.2, stroke: { line: [x - R, y + 200, x + R, y - 200], stops: [[0, B, 2], [0.5, B, 0.9], [1, A, 1.6]] } }))
  const r = dice(7 + t.draw * 1009), dust = [0, 1].map(k => Array.from({ length: k ? 30 : 160 }, () => round(+(r() * W).toFixed(0), +(r() * H).toFixed(0), +(k ? 1.4 + r() : 0.5 + r() * 0.8).toFixed(1))).join(''))
  const all: [number, number, string, string, 'bands' | 'craters' | 'ice', number, boolean?][] = [[2.5, 13, C, B, 'ice', 3], [1.15, 21, A, B, 'craters', 5], [2.35, 34, B, C, 'craters', 12], [0.62, 44, C, B, 'ice', 9], [1.62, 74, A, B, 'bands', 21, true], [2.5, 50, B, A, 'bands', 33]]
  return { focus: x - 60, planes: [{ up: 0, pieces: [glow(x, y, 950, [[0, B, 1.6], [1, B, 0]]), glow(150, 980, 700, [[0, C, 0.9], [1, C, 0]]), { d: dust[0], fill: air('var(--ink)', 26) }, { d: dust[1], fill: air(A, 50) }] },
    { up: 16, pieces: arcs(Math.PI, TAU) }, { up: 20, pieces: [glow(x, y, 330, [[0, A, 3], [0.3, A, 1.4], [1, A, 0]]), { d: round(x, y, 82), fill: { round: [x, y, 84], stops: [[0, 'var(--pale)'], [0.55, solid(A, 4.2)], [1, solid(A, 3.7)]] } }] },
    ...[[0, 1], [2, 3], [4], [5]].map((group, i): Plane => ({ up: [26, 40, 62, 74][i], pieces: [...(i ? [] : arcs(0, Math.PI)), ...group.filter(g => g < t.amount).flatMap(g => { const [a, R, ...look] = all[g]; return planet(...at(Rs[g], on(a)), R * size, ...look) })] }))] }
}
/** A city by the water after sunset: what is left of the day lies behind it, and its lights in the water. */
export function city(t: Set): Scene {
  const [A, B, C] = colours(t), shore = 730, v0 = vary(t, 1), gx = Math.round(v0(1080, 420, 1240)), high = t.shape / 100, n = t.amount, planes: Plane[] = [back([[0, solid(B, 0.35)], [0.3, solid(A, 0.45)], [0.58, solid(A, 1.5)], [0.73, solid(C, 2.3)], [1, solid(C, 1)]]), { up: 6, pieces: [glow(gx, shore + 20, 760, [[0, C, 2.6], [0.3, A, 1.7], [1, A, 0]]), { d: round(gx, shore - 150, 92), fill: 'var(--daysun)' }] }], mirror: string[] = ['', '', '']
  for (let k = 3 - n; k < 3; k++) {
    const near = k / 2, r = dice(733 + k * 19 + t.draw * 1009), pieces: Piece[] = [], win = ['', '', ''], signs: Piece[] = []; let d = '', edge = '', x = -130
    const tone = `var(--town${k + 1})`
    while (x < 1710) {
      const w = [34, 56, 84][k] + r() * [40, 54, 70][k], mid = Math.abs(x + w / 2 - gx), dip = k === 2 ? Math.min(1, 0.3 + mid / 700) : 1, h = ([250, 230, 190][k] + r() ** 2 * [270, 250, 210][k]) * dip * high, y = shore - h, kind = r(), box = (a: number, b: number, top: number) => { d += `M${f(a)} ${shore + 4}V${f(top)}H${f(b)}V${shore + 4}z`; edge += `M${f(a)} ${f(top)}H${f(b)}` }
      box(x, x + w, y)
      if (kind < 0.3) { box(x + w * 0.16, x + w * 0.84, y - 18 - 12 * near); box(x + w * 0.32, x + w * 0.68, y - 38 - 20 * near); d += `M${f(x + w / 2 - 1)} ${f(y - 30)}v-${f(44 + r() * 40)}h2.4v90z` }
      else if (kind < 0.45) d += `M${f(x + w * 0.7)} ${f(y + 2)}v-${f(28 + r() * 30)}h2v60z`
      else if (kind < 0.62) { const q = 7 + 6 * near, cx = x + w * 0.3; d += `M${f(cx - q)} ${f(y + 1)}v-${f(q)}h1.6v${f(q)}zM${f(cx + q - 1.6)} ${f(y + 1)}v-${f(q)}h1.6v${f(q)}zM${f(cx - q - 1)} ${f(y - q)}v-${f(q * 1.5)}l${f(q + 1)}-${f(q * 0.6)}l${f(q + 1)} ${f(q * 0.6)}v${f(q * 1.5)}z` }
      else if (kind < 0.8) d += `M${f(x + w * 0.55)} ${f(y + 1)}v-${f(8 + 5 * near)}h${f(w * 0.28)}v${f(8 + 5 * near)}z`
      if (k) { // Rows of windows, some floors all lit.
        const sx = [0, 8.5, 12.5][k], sy = [0, 11, 16][k], bw = [0, 4, 6.4][k], bh = [0, 5.4, 8][k], cols = Math.floor((w - 8) / sx), off = (w - (cols * sx - (sx - bw))) / 2, busy = 0.1 + r() * 0.3, main = r() < 0.6 ? 2 : r() < 0.5 ? 0 : 1
        for (let wy = y + 10; wy < shore - 14; wy += sy) { const all = r() < 0.05; for (let c = 0; c < cols; c++) if (all || r() < busy) win[r() < 0.86 ? main : Math.floor(r() * 3)] += `M${f(x + off + c * sx)} ${f(wy)}h${bw}v${bh}h-${bw}z` }
        mirror[main] += `M${f(x + w * (0.2 + r() * 0.5))} ${shore + 8}h${f(3 + r() * 7)}v${f(70 + r() * 190)}h-${f(3 + r() * 5)}z` }
      if (k === 2 && r() < 0.5 && h > 150) { const c = r() < 0.5 ? A : B, sx = x + w - 15, sh = 54 + r() * 46; signs.push(glow(+f(sx + 5), +f(y + 30 + sh / 2), 70, [[0, c, 2], [1, c, 0]]), { d: `M${f(sx)} ${f(y + 30)}h10v${f(sh)}h-10z`, fill: solid(c, 4.2) }); mirror[c === A ? 0 : 1] += `M${f(sx - 2)} ${shore + 6}h14v${f(200 + r() * 60)}h-14z` }
      x += w + (r() < 0.22 ? 6 + 16 * near : 0)
    }
    pieces.push({ d, fill: down(shore - 420, shore, [[0, tone], [1, `color-mix(in oklab,${tone} 72%,${A})`]]) }, { d: edge, stroke: air(k < 2 ? C : A, 16 + 10 * k), width: 1 }, ...win.map((q, i): Piece => ({ d: q || 'M0 0', fill: air([A, B, 'var(--lamp)'][i], 46 + 34 * near) })), ...signs)
    planes.push({ up: 10 + 14 * k, pieces })
  }
  const r = dice(5); let ripple = ''; for (let i = 0; i < 90; i++) { const s = r() ** 0.8, yy = shore + 14 + s * 290, cx = r() * W, w = (24 + r() * 90) * (0.5 + s); ripple += `M${f(cx - w)} ${f(yy)}Q${f(cx)} ${f(yy - 1.5 - 3 * s)} ${f(cx + w)} ${f(yy)}Q${f(cx)} ${f(yy + 1.5 + 2.5 * s)} ${f(cx - w)} ${f(yy)}` }
  planes.push({ up: 40, pieces: [{ d: `M-100 ${shore}H1700V1300H-100z`, fill: down(shore, 1000, [[0, solid(C, 1.7)], [0.25, solid(A, 1.2)], [1, 'var(--town3)']]) }, ...mirror.map((q, i): Piece => ({ d: q || 'M0 0', fill: { line: [0, shore, 0, shore + 260], stops: [[0, [A, B, 'var(--lamp)'][i], 1.9], [1, [A, B, 'var(--lamp)'][i], 0]] } })), { d: ripple, fill: 'var(--ripple)' }, { d: `M-100 ${shore - 3}H1700v7H-100z`, fill: 'var(--town3)' }] })
  return { focus: 1060, planes }
}
/** The sunset of the 80s: a sun in slices, mountains of facets with lit edges, and a floor of lines. */
export function retro(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), x = Math.round(v0(1080, 480, 1160)), y = Math.round(v0(430, 380, 500)), n = t.amount, high = t.shape / 100, R = 250, hz = 650; let sun = ''
  const w = (q: number) => Math.sqrt(Math.max(0, R * R - (q - y) ** 2)), slice = (a: number, b: number) => { sun += `M${f(x - w(a))} ${f(a)}H${f(x + w(a))}A${R} ${R} 0 0 1 ${f(x + w(b))} ${f(b)}H${f(x - w(b))}A${R} ${R} 0 0 1 ${f(x - w(a))} ${f(a)}z` }
  // Whole at the top; the gaps grow from hairlines below the middle.
  let top = y - R; for (let i = 0; i < n; i++) { const cut = y + 6 + (i * 248) / n, gap = (2.5 + i * 2.1) * Math.min(1.6, 8 / n); slice(top, Math.min(cut, y + R)); top = cut + gap; if (top > y + R - 4) break }
  const rays = Array.from({ length: 81 }, (_, i) => `M${x + (i - 40) * 22} ${hz}L${x + (i - 40) * 235} 1300`).join(''), rungs = Array.from({ length: 19 }, (_, i) => `M-100 ${f(hz + 460 * (i / 18) ** 2.3)}H1700`).join('')
  const range = (seed: number, peaks: number, step: number, open: number): Piece[] => {
    const r = dice(seed), cols = Math.ceil(1900 / step), rows = 4, peak = Array.from({ length: cols + 1 }, (_, i) => { const px = -150 + i * step, out = Math.min(1, Math.max(0, (Math.abs(px - x) - open) / 520)); return peaks * out ** 0.8 * (i % 2 ? 0.7 + r() * 0.5 : 0.3 + r() * 0.35) })
    const at = Array.from({ length: rows + 1 }, (_, j) => peak.map((h, i): P => { const s = j / rows; return [-150 + i * step + (j && j < rows ? (r() - 0.5) * step * 0.6 : 0), hz - h * s ** 1.15 * (j < rows && j ? 0.75 + r() * 0.4 : 1)] })), tone = ['', '', '', '']
    let edges = ''
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) { const [a, b, c, d] = [at[j][i], at[j][i + 1], at[j + 1][i], at[j + 1][i + 1]]; for (const q of i % 2 ? [[a, b, c], [b, d, c]] : [[a, b, d], [a, d, c]]) { const lean = (q[2][1] - q[0][1]) * (q[1][0] - q[0][0]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]); if (Math.abs(lean) < 20) continue
      const mx = (q[0][0] + q[1][0] + q[2][0]) / 3, facing = (mx < x ? i % 2 === 0 : i % 2 === 1) ? 1 : 0; tone[Math.min(3, facing * 2 + (r() < 0.45 ? 1 : 0))] += path(q) + 'z'; edges += path(q) + 'z' } }
    const body = path([[-150, hz], ...at[rows], [1750, hz]]) + 'z'
    return [{ d: body, fill: 'var(--rock)' }, ...tone.map((d, i): Piece => ({ d: d || 'M0 0', fill: air([B, B, A, A][i], [6, 18, 26, 44][i]) })), { d: edges, stroke: down(hz - peaks, hz, [[0, A, 2.6], [1, B, 0.7]]), width: 1 }, { d: path(at[rows]), stroke: air(C, 85), width: 1.8 }]
  }
  const r = dice(66), stars = Array.from({ length: 90 }, () => round(+(r() * W).toFixed(0), +(r() ** 1.4 * 480).toFixed(0), +(0.6 + r() * 1.2).toFixed(1))).join('')
  return { focus: x, planes: [back([[0, 'var(--bg)'], [0.28, solid(B, 0.9)], [0.5, solid(A, 1.5)], [0.65, solid(C, 2.4)], [0.651, solid(A, 0.6)], [1, 'var(--bg)']]), { up: 4, pieces: [{ d: stars, fill: 'var(--starlit)' }] },
    { up: 8, pieces: [glow(x, y, 560, [[0, A, 3], [0.42, A, 1.7], [1, A, 0]]), { d: sun, fill: down(y - R, y + R, [[0, 'var(--suntop)'], [0.42, solid(C, 4.4)], [0.75, solid(A, 4.4)], [1, solid(B, 4)]]) }] },
    { up: 13, pieces: range(12 + t.draw * 1009, 210 * high, 62, 120) }, { up: 18, pieces: range(37 + t.draw * 1009, 120 * high, 46, 210) },
    { up: 24, pieces: [{ d: `M-100 ${hz}H1700V1300H-100z`, fill: down(hz, 1000, [[0, solid(A, 1.5)], [0.2, solid(B, 0.7)], [1, 'var(--bg)']]) }, glow(x, hz, 420, [[0, C, 1.5], [1, C, 0]]), { d: `M-100 ${hz}H1700`, stroke: { line: [0, hz, W, hz + 1], stops: [[0, A, 2], [0.67, 'var(--suntop)', 4.4], [1, A, 2]] }, width: 2.4 }, { d: rays, width: 1.5, stroke: down(hz, 1050, [[0, A, 1.6], [1, B, 2.9]]) }, { d: rungs, width: 1.6, stroke: { line: [0, hz, W, hz + 1], stops: [[0, B, 1.4], [0.66, A, 3.2], [1, B, 1.6]] } }] }] }
}
/** Above the clouds at the end of the day. */
export function clouds(t: Set): Scene {
  const [A, B, C] = colours(t), v0 = vary(t, 1), sx = Math.round(v0(1120, 420, 1240)), n = t.amount, size = t.shape / 100, planes: Plane[] = [back([[0, solid(A, 1.9)], [0.4, solid(B, 1.1)], [0.7, solid(C, 1.3)], [1, solid(C, 0.6)]]), { up: 6, pieces: [glow(sx, 400, 620, [[0, C, 2.4], [0.4, C, 0.9], [1, C, 0]]), { d: round(sx, 380, 70), fill: 'var(--sunlit)' }] }]
  for (let k = 0; k < n; k++) { const near = k / (n - 1), r = dice(270 + k * 23 + t.draw * 1009), base = 430 + 500 * near ** 1.05, p = r() * TAU; let d = '', x = -140
    while (x < 1760) { const big = Math.max(0.12, 0.5 + 0.5 * Math.sin(x / (210 + 90 * near) + p)) , R = (20 + 66 * big * (0.7 + 0.5 * r())) * (0.6 + 0.95 * near) * size; d += round(+f(x), +f(base - R * 0.55 * big - big * 46 * (0.6 + near) * r()), +f(R)); x += R * (0.62 + 0.3 * r()) }
    planes.push({ up: 14 + 120 * near, side: k % 2 ? 24 : -24, pieces: [{ d: d + `M-140 ${f(base - 16 - 14 * near)}V1400H1760V${f(base - 16 - 14 * near)}z`, sunk: true, fill: down(base - 170 * (0.6 + 0.6 * near), base + 150, [[0, `color-mix(in oklab,var(--puff) ${Math.round(70 + 25 * near)}%,${C})`], [0.45, `color-mix(in oklab,var(--puff) 72%,${B})`], [1, `color-mix(in oklab,var(--puff) 48%,${A})`]]) }] }) }
  return { focus: sx - 40, planes }
}
/** Slabs that stand on an empty plain, with the light behind them. */
export function slabs(t: Set): Scene {
  const [A, B, C] = colours(t), hz = 660, lx = Math.round(vary(t, 1)(1110, 560, 1150)), tall = t.shape / 100, r = dice(9 + t.draw * 1009)
  const slab = (cx: number, base: number, w: number, h: number, side: number, near: number): Piece[] => { h *= tall; const left = cx < lx, a = cx - w / 2, b = cx + w / 2, e = left ? b : a, o = left ? side : -side, up = side * 0.2, dir = (cx - lx) / 500
    return [{ d: `M${f(a)} ${f(base)}L${f(b)} ${f(base)}L${f(b + dir * 420 + 60)} 1300L${f(a + dir * 420 - 60)} 1300z`, fill: down(base, base + 330, [[0, 'var(--cast)', 2.2], [1, 'var(--cast)', 0]]) },
      { d: `M${f(e)} ${f(base)}V${f(base - h)}l${f(o)} ${f(up)}V${f(base - up)}z`, fill: down(base - h, base, [[0, solid(A, 3.8)], [0.6, solid(A, 2.4)], [1, solid(A, 1.3)]]) },
      { d: `M${f(a)} ${f(base)}V${f(base - h)}H${f(b)}V${f(base)}z`, fill: down(base - h, base, [[0, `color-mix(in oklab,var(--slab) ${Math.round(70 + near * 30)}%,${A})`], [0.55, `color-mix(in oklab,var(--slab) ${Math.round(72 + near * 24)}%,var(--slabfoot))`], [1, 'var(--slabfoot)']]) },
      { d: `M${f(e)} ${f(base)}V${f(base - h)}`, stroke: down(base - h, base, [[0, 'var(--glint)', 4], [1, A, 1.6]]), width: 1.6 + near * 1.4 }, { d: `M${f(a)} ${f(base - h)}H${f(b)}`, stroke: air(A, 55), width: 1.2 }] }
  const ours: Parameters<typeof slab>[] = [[850, hz + 8, 24, 120, 7, 0], [1385, hz + 10, 20, 96, 6, 0.1], [1290, hz + 9, 28, 150, 8, 0.1], [655, hz + 12, 34, 190, 10, 0.2], [1110, hz + 26, 118, 430, 0, 0.5], [430, hz + 60, 92, 400, 28, 0.7], [1500, hz + 74, 112, 470, 34, 0.8], [120, hz + 170, 190, 690, 58, 1]]
  // The large one stands before the light; the others are further from it the nearer they are.
  const all = t.draw || t.amount !== 8 ? Array.from({ length: t.amount }, (_, i): (typeof ours)[number] => { if (!i) return [lx, hz + 26, 118, 430, 0, 0.5]; const near = t.amount > 2 ? 1 - (i - 1) / (t.amount - 2) : 1, side = i % 2 ? -1 : 1, w = 20 + 150 * near ** 1.6; return [lx + side * (170 + 760 * near + r() * 90), hz + 8 + 160 * near ** 2, w, 100 + 540 * near ** 1.2 * (0.8 + r() * 0.3), w * 0.3, near] }).sort((a, b) => a[5] - b[5]) : ours
  let lines = ''; for (let i = 0; i < 46; i++) { const s = r() ** 1.3, y = hz + 10 + s * 330, x = r() * W, w = (30 + r() * 150) * (0.3 + s); lines += `M${f(x - w)} ${f(y)}h${f(w * 2)}` }
  return { focus: lx - 10, planes: [back([[0, 'var(--plainsky)'], [0.38, solid(A, 0.45)], [0.66, solid(A, 2)], [0.661, solid(A, 1.1)], [0.8, solid(A, 0.45)], [1, 'var(--plain)']]),
    { up: 5, pieces: [glow(lx, hz - 40, 660, [[0, A, 3], [0.35, A, 1.3], [1, A, 0]]), glow(lx, hz - 60, 270, [[0, 'var(--glint)', 2.4], [1, 'var(--glint)', 0]])] }, { up: 9, pieces: [{ d: `M-100 ${hz}H1700`, stroke: { line: [0, hz, W, hz + 1], stops: [[0, A, 0.8], [0.69, 'var(--glint)', 4.4], [1, A, 1]] }, width: 1.8 }, { d: lines, stroke: air(A, 20), width: 1.2 }] },
    ...[[0, 0.3], [0.3, 0.6], [0.6, 0.9], [0.9, 1.1]].map(([from, to], i): Plane => ({ up: [12, 26, 40, 74][i], pieces: all.filter(q => q[5] >= from && q[5] < to).flatMap(q => slab(...q)) })).filter(p => p.pieces.length)] }
}
/** Young leaves, close by, with the light through them. */
export function leaves(t: Set): Scene {
  const [A, B] = colours(t), size = t.shape / 100, planes: Plane[] = [{ up: 0, pieces: [{ d: ALL, fill: { line: [0, 0, W, H], stops: [[0, solid(B, 0.9)], [0.5, solid(A, 0.4)], [1, solid(A, 1)]] } }, glow(1050, 260, 760, [[0, 'var(--pale)', 1.5], [0.4, A, 0.9], [1, A, 0]])] }]
  const thicket = (seed: number, many: number, tone: string, up: number, low: number) => { const r = dice(seed); let d = ''
    for (let i = 0; i < many; i++) { const sx = -40 + ((i + r()) / many) * 1680, an = -Math.PI / 2 + (r() - 0.5) * 0.7, long = low * (0.65 + r() * 0.6), n = 7 + Math.round(r() * 3), bend = (r() - 0.5) * 0.7, at = (s: number): P => [sx + Math.cos(an + bend * s) * long * s, 1080 + Math.sin(an + bend * s) * long * s]
      for (let j = 0; j <= 14; j++) { const [a, b] = at(j / 14), [c, e] = at(Math.min(1, (j + 1) / 14)); d += `M${f(a - 1.6)} ${f(b)}L${f(c - 1.2)} ${f(e)}L${f(c + 1.2)} ${f(e)}L${f(a + 1.6)} ${f(b)}z` }
      for (let j = 1; j <= n; j++) for (const side of j === n ? [0] : [-1, 1]) { const s = 0.2 + (0.8 * j) / n, [px, py] = at(s), a = an + bend * s * 1.6 + side * (0.95 - 0.3 * s), L = (52 + 56 * Math.sin(Math.PI * Math.min(0.94, s))) * (low / 520), w = L * 0.3, c = Math.cos(a), e = Math.sin(a), q = (u: number, v: number) => `${f(px + u * L * c - v * w * e)} ${f(py + u * L * e + v * w * c)}`; d += `M${q(0, 0)}C${q(0.25, -1)} ${q(0.7, -1)} ${q(1, 0)}C${q(0.7, 1)} ${q(0.25, 1)} ${q(0, 0)}z` } }
    return { up, pieces: [{ d, fill: tone }] } }
  planes.push(thicket(91 + t.draw * 1009, 15, solid(A, 0.95), 8, 780), thicket(37 + t.draw * 1009, 13, solid(A, 1.35), 14, 560))
  for (let k = 0; k < 3; k++) {
    const near = k / 2, r = dice(520 + k * 7 + t.draw * 1009), pieces: Piece[] = [], stems = ([[[1330, 1130, -1.9, 900], [420, 1130, -1.25, 760], [880, 1130, -1.6, 560], [180, 1130, -1.7, 640], [1130, 1140, -1.45, 620]], [[1660, 1060, -2.35, 860], [60, 1130, -1.05, 780], [1040, 1140, -1.45, 420], [640, 1150, -1.8, 470], [1560, -90, 2.2, 430]], [[1720, 640, -2.75, 640], [-90, 900, -0.75, 560], [1420, 1160, -2.0, 420], [-60, -70, 0.75, 430], [330, 1180, -1.3, 380]]] as [number, number, number, number][][])[k].slice(0, Math.ceil((t.amount * [5, 5, 5][k]) / 15))
    for (const [sx, sy, an, long] of stems) {
      const bend = (r() - 0.5) * 0.8, n = Math.round(4 + long / 230), at = (s: number): [number, number, number] => { const a = an + bend * s; return [sx + Math.cos(an + bend * s * 0.5) * long * s, sy + Math.sin(an + bend * s * 0.5) * long * s, a] }
      const line: P[] = Array.from({ length: 25 }, (_, i) => { const [a, b] = at(i / 24); return [a, b] })
      pieces.push({ d: path(line), stroke: solid(A, 1.7 + near), width: 3 + near * 4 })
      // Every other leaf lies over the next, which takes a few paths a stem instead of three a leaf.
      const [fx, fy] = at(1), along = (from: number, to: number): Fade => ({ line: [sx, sy, fx, fy], stops: [[0.1, solid(A, from)], [1, solid(A, to)]] }), sets = [0, 1].map(() => ({ lit: '', dim: '', veins: '' }))
      for (let i = 1; i <= n; i++) for (const side of i === n ? [0] : [-1, 1]) {
        const s = 0.16 + (0.84 * i) / n, [px, py, dir] = at(s), a = dir + side * (0.95 - 0.35 * s + r() * 0.15), L = (74 + 120 * Math.sin(Math.PI * Math.min(0.95, s * 0.8 + 0.12))) * (0.6 + near * 0.95) * size, w = L * 0.27, c = Math.cos(a), e = Math.sin(a), q = (u: number, v: number) => `${f(px + u * L * c - v * w * e)} ${f(py + u * L * e + v * w * c)}`, tip = q(1, side * 0.35)
        const half = (v: number) => `M${q(0, 0)}C${q(0.22, v)} ${q(0.66, v * 1.02)} ${tip}Q${q(0.5, side * 0.1)} ${q(0, 0)}z`
        const set = sets[i % 2]; set.lit += half(-1); set.dim += half(1)
        set.veins += `M${q(0, 0)}Q${q(0.5, side * 0.1)} ${tip}`; for (const u of [0.24, 0.42, 0.6, 0.76]) for (const v of [-1, 1]) set.veins += `M${q(u, side * 0.1 * u)}Q${q(u + 0.09, v * 0.32)} ${q(u + 0.15, v * 0.52 * Math.sin(Math.PI * u) ** 0.6)}`
      }
      sets.forEach((q, i) => pieces.push({ d: q.dim, fill: along(1.1 + near * 0.3 + i * 0.2, 1.8 + near * 0.5 + i * 0.25) }, { d: q.lit, fill: along(1.5 + near * 0.5 + i * 0.2, 2.5 + near * 0.6 + i * 0.4) }, { d: q.veins, stroke: 'var(--rib)', width: 0.8 + near * 0.6 }))
    }
    planes.push({ up: 16 + 90 * near, side: [6, -12, 20][k], pieces })
  }
  return { focus: 1120, planes }
}
type Cog = { x: number; y: number; m: number; teeth: number; R: number; from: number; way: number; kind: number }
/** Clockwork: a huge old machine, in depth. Vast wheels far in, the train with wheels stacked on its axles, and dark ones close by.
 * The teeth of a layer fit, so that its wheels turn each other as the page scrolls. */
export function cogs(t: Set): Scene {
  const [A, B, C] = colours(t), r = dice(4 + t.draw * 1009), big = t.shape / 100, x0 = Math.round(vary(t, 1)(1000, 640, 1060)), y0 = Math.round(vary(t, 2)(470, 380, 600))
  const cog = (x: number, y: number, m: number, teeth: number, from: number, way: number, kind: number): Cog => ({ x, y, m, teeth, R: (m * teeth) / 2, from, way, kind })
  const at = (c: { x: number; y: number }, R: number, a: number) => [c.x + Math.cos(a) * R, c.y + Math.sin(a) * R] as const
  /** One more in a layer, against one that is there and touching no other. */
  const join = (layer: Cog[], sizes: number[], room: number) => {
    for (let i = 0; i < 400; i++) {
      const to = layer[Math.floor(r() * layer.length)], teeth = sizes[Math.floor(r() * sizes.length)], a = r() * TAU, [x, y] = at(to, (to.m * (to.teeth + teeth)) / 2, a), R = (to.m * teeth) / 2
      if (x < -room || x > W + room || y < -room || y > H + room || layer.some(c => c !== to && Math.hypot(c.x - x, c.y - y) < c.R + R + c.m * 2.4)) continue
      // A tooth of one stands in a gap of the other.
      const share = (((a - to.from) * to.teeth) / TAU) % 1
      layer.push(cog(x, y, to.m, teeth, a + Math.PI - ((0.5 - share) * TAU) / teeth, -to.way, layer.length)); return
    }
  }
  const side = x0 > 800 ? 1 : -1, mid = [cog(x0, y0, 14 * big, 50, 0.1, 1, 0)], far: Cog[] = [], near: Cog[] = []
  // Which layer each next wheel goes to, so that few of them are a machine too.
  for (const layer of 'nfmnfmmfn'.slice(0, t.amount - 1)) {
    if (layer === 'm') join(mid, [22, 28, 34, 40], 60)
    else if (layer === 'f') { if (far.length) join(far, [24, 30, 38], 160); else far.push(cog(800 - side * 430, 270, 21 * big, 44, 0.3, -1, 2)) }
    else near.push(near.length === 0 ? cog(800 - side * 610, 1040, 25 * big, 36, 0.2, 1, 3) : near.length === 1 ? cog(800 + side * 790, 1010, 23 * big, 30, 0, -1, 1) : cog(800 - side * 700, -90, 23 * big, 26, 0, -1, 2))
  }
  /** Worn teeth: no two are quite as long. */
  const rim = (c: Cog) => { const wear = dice(c.teeth * 31 + c.kind); return path(Array.from({ length: c.teeth }, (_, k) => { const tip = 0.9 - wear() * 0.28; return [[-0.29, -1.15], [-0.24, -0.35], [-0.12, tip], [0.12, tip - wear() * 0.12], [0.24, -0.35], [0.29, -1.15]].map(([w, h]) => at(c, c.R + h * c.m, c.from + ((k + w) * TAU) / c.teeth)) }).flat()) + 'z' }
  const band = (c: Cog) => c.R - c.m * 1.3 - c.R * 0.15
  /** What is cut out between the hub and the band: straight arms, holes, a cross, or bent arms. */
  const open = (c: Cog) => {
    const kind = c.kind % 4, high = band(c), low = c.R * 0.36
    if (kind === 1) return Array.from({ length: 6 }, (_, k) => { const [x, y] = at(c, (high + low) / 2 + c.R * 0.01, c.from + (k * TAU) / 6); return round(x, y, (high - low) * 0.44) }).join('')
    const arms = [6, 0, 4, 5][kind], bend = kind === 3 ? 0.55 : 0
    const edge = (q: number, k: number, s: number) => at(c, q, c.from + ((k + 0.5) * TAU) / arms + bend * ((q - low) / (high - low)) ** 1.4 + s * (Math.PI / arms - Math.asin((c.R * (0.085 - 0.03 * ((q - low) / (high - low)))) / q)))
    const up = Array.from({ length: bend ? 15 : 5 }, (_, j) => low + ((high - low) * j) / (bend ? 14 : 4))
    return Array.from({ length: arms }, (_, k) => path([...up.map(q => edge(q, k, -1)), ...Array.from({ length: 19 }, (_, j) => edge(high, k, -0.9 + j * 0.1)), ...up.map(q => edge(q, k, 1)).reverse(), ...Array.from({ length: 7 }, (_, j) => edge(low, k, 0.75 - j * 0.25))]) + 'z').join('')
  }
  const dots = (c: Cog, R: number, n: number, size: number) => Array.from({ length: n }, (_, k) => { const [x, y] = at(c, R, c.from + ((k + 0.5) * TAU) / n); return round(x, y, size) }).join('')
  /** A scale cut in the metal, as on an old instrument: a longer line at every fifth. */
  const scale = (c: { x: number; y: number }, R: number, n: number, long: number) => Array.from({ length: n }, (_, k) => path([at(c, R, (k * TAU) / n), at(c, R - (k % 5 ? long * 0.5 : long), (k * TAU) / n)])).join('')
  /** Green that crept over the band in thin, uneven flecks, more of them near one side. */
  const patina = (c: Cog) => { const n = dice(c.teeth * 7 + c.kind), low = band(c) + 3, high = c.R - c.m * 1.3; return Array.from({ length: 46 }, () => { const a = c.from + 0.6 + (n() + n() + n() - 1.5) * 3.4, q = low + (high - low) * n(), long = c.R * (0.012 + n() ** 3 * 0.09), thick = Math.min(high - q, q - low, long * 0.5) * (0.35 + n() * 0.6), x = Array.from({ length: 10 }, (_, j) => { const w = (j / 10) * TAU, k = 0.7 + n() * 0.45; return at(c, q + Math.sin(w) * thick * k, a + (Math.cos(w) * long * k) / q) }); return path(x) + 'z' }).join('') }
  const slope = (c: Cog, R: number, stops: Stop[]): Fade => ({ line: [c.x - R * 0.7, c.y - R * 0.7, c.x + R * 0.7, c.y + R * 0.7], stops })
  const metal = (c: Cog, R: number, colour: string, much: number) => slope(c, R, [[0, solid(colour, 2.1 * much)], [0.3, solid(colour, 1.2 * much)], [0.52, solid(colour, 1.65 * much)], [0.72, solid(colour, 0.95 * much)], [1, solid(colour, 1.25 * much)]])
  const shine = (c: Cog, R: number, colour: string, see: number) => slope(c, R, [[0, 'var(--shine)', see], [0.5, colour, see * 0.5], [1, 'var(--shine)', see * 0.3]])
  const shade = (c: Cog, R: number, see: number): Piece => ({ d: round(c.x, c.y, R * 1.1 + 26), fill: { round: [c.x, c.y, R * 1.1 + 26], stops: [[0.55, 'var(--cast)', 0], [0.8, 'var(--cast)', see], [1, 'var(--cast)', 0]] } })
  /** Hub, bolts and the pin that holds it. */
  const axle = (c: Cog, R: number, colour: string, top: string): Piece[] => [{ d: round(c.x, c.y, R), fill: metal(c, R, colour, 1.2), stroke: shine(c, R, colour, 2.4), width: 1.4 }, { d: dots(c, R * 0.76, 8, R * 0.075), fill: 'var(--slot)' }, { d: round(c.x, c.y, R * 0.5), fill: metal(c, R * 0.5, top, 1.7), stroke: 'var(--slot)', width: 2 }, { d: path([at(c, R * 0.36, c.from), at(c, -R * 0.36, c.from)]) + path([at(c, R * 0.36, c.from + TAU / 4), at(c, -R * 0.36, c.from + TAU / 4)]), stroke: 'var(--slot)', width: R * 0.1 }]
  const wheel = (c: Cog, i: number): Piece[] => {
    const colour = i % 3 === 1 ? C : i % 3 === 2 ? B : A, over = i % 3 === 1 ? A : C, n = Math.max(12, Math.round(c.teeth * 0.42)), small: Cog = { ...c, teeth: n, m: c.m * 0.92, R: (c.m * 0.92 * n) / 2, from: c.from + 0.2 }, high = c.R - c.m * 1.5
    return [shade(c, c.R, 1.3), { d: rim(c) + open(c), holes: true, fill: metal(c, c.R, colour, 0.95), stroke: shine(c, c.R, colour, 2.6), width: 1.5 },
      ...(colour === B ? [] : [{ d: patina(c), fill: solid(B, 1.25) }]),
      { d: round(c.x, c.y, high) + round(c.x, c.y, high - c.R * 0.075) + round(c.x, c.y, band(c) + 3), stroke: shine(c, c.R, colour, 1.5), width: 1.3 }, { d: scale(c, high, c.teeth * 2, c.R * 0.07), stroke: 'var(--slot)', width: 1.4 }, { d: dots(c, band(c) + c.R * 0.036, 12, Math.max(2.4, c.R * 0.012)), fill: solid(over, 2.6) },
      // The smaller one on the same axle.
      shade(small, small.R, 1.8), { d: rim(small), fill: metal(small, small.R, over, 1.15), stroke: shine(small, small.R, over, 2.8), width: 1.3 }, { d: round(c.x, c.y, small.R - c.m * 1.5), stroke: 'var(--slot)', width: 1.6 }, ...axle(c, small.R * 0.56, colour, over)]
  }
  const dial = { x: x0 + side * 40, y: y0 - 20 }, D = 600 * big
  const deep = (c: Cog): Piece[] => [{ d: rim(c) + open(c), holes: true, fill: solid(A, 0.5), stroke: solid(A, 0.95), width: 1.5 }, { d: round(c.x, c.y, c.R - c.m * 1.6) + round(c.x, c.y, c.R * 0.2), stroke: solid(A, 0.85), width: 2 }]
  const close = (c: Cog): Piece[] => [shade(c, c.R, 2.4), { d: rim(c) + open(c), holes: true, fill: slope(c, c.R, [[0, solid('var(--near)', 3.4)], [1, solid('var(--near)', 2.6)]]), stroke: shine(c, c.R, A, 2), width: 2.2 }, { d: round(c.x, c.y, c.R - c.m * 1.5) + round(c.x, c.y, band(c) + 5) + round(c.x, c.y, c.R * 0.24), stroke: shine(c, c.R, A, 1), width: 2 }, { d: dots(c, (c.R - c.m * 1.5 + band(c) + 5) / 2, 20, c.R * 0.017), fill: solid(A, 1.5) }, { d: dots(c, c.R * 0.3, 10, c.R * 0.014), fill: solid(A, 1.5) }]
  const turning = (up: number, much: number, draw: (c: Cog, i: number) => Piece[]) => (c: Cog, i: number): Plane => ({ up, turn: (c.way * much) / c.teeth, about: [c.x, c.y], pieces: draw(c, i) })
  return { focus: x0, planes: [
    { up: 0, pieces: [{ d: ALL, fill: { line: [0, 0, W, H], stops: [[0, solid(A, 0.3)], [0.5, solid(A, 0.1)], [1, solid(B, 0.25)]] } }, glow(x0, y0, 900, [[0, C, 1.5], [0.4, A, 0.8], [1, A, 0]])] },
    ...far.map(turning(10, 620, deep)),
    { up: 22, turn: -7, about: [dial.x, dial.y], pieces: [{ d: round(dial.x, dial.y, D) + round(dial.x, dial.y, D * 0.84), holes: true, fill: solid(C, 0.75), stroke: solid(C, 1.5), width: 1.5 }, { d: scale(dial, D * 0.985, 180, D * 0.05) + round(dial.x, dial.y, D * 0.925), stroke: solid(C, 1.7), width: 1.6 }, { d: scale(dial, D * 0.905, 60, D * 0.045), stroke: solid(C, 1.7), width: 3 }] },
    ...mid.map(turning(34, 1500, wheel)), ...near.map(turning(80, 1100, close))] }
}
export const NAMED: Record<string, (t: Set) => Scene> = { stems, arcade, leaves, dunes, embers, marble, slabs, moons, planets, city, retro, clouds, cogs, threads }
