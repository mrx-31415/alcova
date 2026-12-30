/** Drawn from light, depth and one large shape: a flame for Hearth, a pyramid for Egypt, a red sun for Kyoto and a fan for Art deco. */
import { dice, mix, round } from './backdrop'
import { ALL, H, W, colours, down, glow, path, solid, vary, type P, type Piece, type Plane, type Scene, type Set, type Stop } from './pieces'
/** One tongue of a flame: it sways, is wide low down and drawn out to a point. */
function tongue(x: number, foot: number, wide: number, tall: number, sway: number, turn: number): string {
  const left: P[] = [], right: P[] = [], n = 48
  for (let i = 0; i <= n; i++) {
    const t = i / n, y = foot - tall * t, mid = x + sway * (Math.sin(t * 3.7 + turn) - Math.sin(turn)) * t ** 1.15, half = wide * (1 - t) ** 1.15 * (0.62 + 0.75 * Math.sin(Math.PI * (t * 0.78 + 0.1)))
    left.push([mid - half, y]); right.unshift([mid + half, y])
  }
  return path([...left, ...right]) + 'z'
}
/** One flame inside the other, each a flat colour a step nearer the light. */
export function flame(t: Set): Scene {
  const [A, , C] = colours(t), v0 = vary(t, 1), x = Math.round(v0(1130, 520, 1200)), sway = v0(190, 120, 250) * (t.draw % 2 ? -1 : 1), turn = v0(0.7, 0.2, 1.3), n = t.amount
  return { focus: x, planes: [{ up: 0, pieces: [{ d: ALL, fill: solid(A, 0.12) }] }, ...Array.from({ length: n }, (_, k): Plane => {
    const s = k / (n - 1)
    return { up: 10 + 56 * s, pieces: [{ d: tongue(x, 1150, 560 - 464 * s ** 0.86, (1080 - 770 * s) * (t.shape / 100), sway * (1 - 0.63 * s), turn), fill: solid(k === n - 1 ? mix(C, 60, A) : A, 0.42 + 1.9 * s ** 1.15) }] }
  })] }
}
/** Vast pyramids and the light that rakes over them. Sand and sky have their own colours, in touches.css. */
export function pyramid(t: Set): Scene {
  const v0 = vary(t, 1), x = Math.round(v0(1040, 640, 1160)), top = Math.round(v0(262, 220, 360)), r = dice(61 + t.draw * 1009), thick = t.shape / 100
  const p = (n: number) => `var(--sand${n})`, mid = (b: number, much: number) => `color-mix(in oklab,${p(b)} ${Math.round(much * 100)}%,${p(3)})`, at = (where: number, colour: string, see: number): Stop => [where, colour, Math.min(1, see) / 0.24]
  const stone = (cx: number, y: number, split: number, far: number): Piece[] => {
    const h = 1240 - y, half = h * 1.24, edge = cx + split * h
    return [{ d: path([[cx, y], [cx + half, 1240], [cx - half, 1240]]) + 'z', fill: { line: [cx, y, cx - half * 0.55, 860], stops: [[0, mid(5, 0.95 * far)], [1, mid(5, 0.4 * far)]] } },
      { d: path([[cx, y], [cx + half, 1240], [edge, 1240]]) + 'z', fill: { line: [cx, y, cx + half * 0.4, 860], stops: [[0, mid(6, 0.74 * far)], [1, mid(6, 0.3 * far)]] } }]
  }
  const dust = (from: number, see: number): Piece => ({ d: `M-100 ${from}H1700V1200H-100z`, fill: down(from, 855, [at(0, p(3), 0), at(0.45, p(3), see * 0.35 * thick), at(1, p(3), see * Math.min(1.15, 0.4 + 0.6 * thick))]) })
  const dune = (y: number, a: number, turn: number, high: string, low: string): Piece => ({ d: path(Array.from({ length: 96 }, (_, i): P => { const q = -120 + i * 19.5; return [q, y - a * Math.sin(q / 420 + turn) - a * 0.28 * Math.sin(q / 190 + turn * 2)] })) + 'V1300H-120z', fill: down(y - a, y + 230, [[0, high], [1, low]]) })
  // The nearest last; the others are smaller, paler and to its sides.
  const others = [[x - 520, 520, 0.2, 0.43], [x + 470, 600, 0.12, 0.3]].slice(0, t.amount - 1).reverse(), a = t.draw ? r() * 5 : 0.6, b = t.draw ? r() * 5 : 2.6
  return { focus: x + 40, planes: [
    { up: 0, pieces: [{ d: ALL, fill: down(0, 860, [[0, p(1)], [0.5, p(2)], [1, p(3)]]) }, glow(300, 640, 980, [at(0, p(4), 0.17), at(0.25, p(4), 0.12), at(0.5, p(4), 0.055), at(0.75, p(4), 0.015), at(1, p(4), 0)])] },
    ...others.map(([cx, y, split, far], i): Plane => ({ up: 8 + 6 * i, soft: 3.5, pieces: [...stone(cx, y, split, far), dust(y + 40, 0.6)] })),
    { up: 26, soft: 1, pieces: [...stone(x, top, 0.16, 1), dust(500, 0.86)] },
    { up: 30, soft: 40, pieces: [{ d: 'M-100 330V620L1700 1010V860z', fill: { line: [-100, 0, 1500, 0], stops: [at(0, p(4), 0.1), at(1, p(4), 0)] } }] },
    { up: 56, soft: 2.5, pieces: [dune(850, 34, a, mid(7, 0.42), mid(7, 0.62))] }, { up: 96, soft: 5, pieces: [dune(945, 46, b, mid(7, 0.8), p(7))] },
  ] }
}
/** The sky, haze and hills of the two below have their own colours, in touches.css: --tone1 to 3 down the sky, 4 the light, 5 and 6 far and near, 7 the theme's own. */
const p = (n: number) => `var(--tone${n})`, mid = (a: number, b: number, much: number) => `color-mix(in oklab,${p(b)} ${Math.round(much * 100)}%,${p(a)})`, at = (where: number, colour: string, see: number): Stop => [where, colour, see / 0.24]
const sky = (to: number, ...more: Piece[]): Plane => ({ up: 0, pieces: [{ d: ALL, fill: down(0, to, [[0, p(1)], [0.5, p(2)], [1, p(3)]]) }, ...more] })
/** A low red sun, and hills in the mist before it. */
export function redsun(t: Set): Scene {
  const x = Math.round(vary(t, 1)(1100, 560, 1200)), y = 440, r = Math.round(236 * (t.shape / 100)), wave = dice(80 + t.draw * 1009), n = t.amount
  const hill = (y: number, a: number, turn: number, high: string, low: string, tilt: number): Piece => ({ d: path(Array.from({ length: 96 }, (_, i): P => { const q = -120 + i * 19.5; return [q, y + (q / 1600 - 0.5) * tilt - a * Math.sin(q / 430 + turn) - a * 0.26 * Math.sin(q / 200 + turn * 2)] })) + 'V1400H-120z', fill: down(y - a - Math.abs(tilt) / 2, y + 230, [[0, high], [1, low]]) })
  const mist = (from: number, to: number, see: number): Piece => ({ d: `M-100 ${from}H1700V1300H-100z`, fill: down(from, to, [at(0, p(3), 0), at(0.45, p(3), see * 0.35), at(1, p(3), see)]) })
  return { focus: x, planes: [
    sky(860, glow(x, y, 760, [at(0, p(7), 0.2), at(0.25, p(7), 0.14), at(0.5, p(7), 0.064), at(0.75, p(7), 0.018), at(1, p(7), 0)])), { up: -14, soft: 1, pieces: [{ d: round(x, y, r), fill: down(y - r, y + r, [at(0, p(7), 0.72), at(0.5, p(7), 0.55), at(1, p(7), 0.04)]) }] },
    ...Array.from({ length: n }, (_, k): Plane => { const s = (k + 1) / n, turn = t.draw ? wave() * 5 : [0.8, 3.6, 2.5, 1.2, 4.4][k]; return { up: 14 + 76 * s ** 1.6, soft: 4, pieces: [hill(960 - 280 * (1 - s) * (n / (n - 1)), 74 - 26 * s, turn, k === n - 1 ? mid(5, 6, 0.75) : mid(3, 5, 0.4 + 0.55 * s), k === n - 1 ? p(6) : mid(3, 5, 0.3 * s), k % 2 ? 80 : -60), ...(k < n - 1 ? [mist(620 + 160 * s, 800 + 130 * s, 0.7)] : [])] } }),
  ] }
}
/** Arches inside each other, and rays from behind them. */
export function fan(t: Set): Scene {
  const x = Math.round(vary(t, 1)(1100, 560, 1200)), y = 1060, n = t.draw ? 9 + 2 * (t.draw % 4) : 11, size = t.shape / 100
  const ray = (k: number) => { const spot = (a: number) => `${Math.round(x - Math.cos(a) * 2200)} ${Math.round(y - Math.sin(a) * 2200)}`, a = (k - 0.5) * (Math.PI / n); return `M${x} ${y}L${spot(a)}L${spot(a + Math.PI / n / 2)}z` }
  const dome = (r: number) => `M${x - r} 1400V${y}A${r} ${r} 0 0 1 ${x + r} ${y}V1400z`
  return { focus: x, planes: [
    sky(1000), { up: 6, pieces: [{ d: Array.from({ length: n + 1 }, (_, k) => ray(k)).join(''), fill: { round: [x, y, 1250], stops: [at(0, p(4), 0.2), at(0.45, p(4), 0.1), at(1, p(4), 0.01)] } }] },
    ...Array.from({ length: t.amount }, (_, k): Plane => { const s = k / (t.amount - 1), r = Math.round((620 - 480 * s ** 0.94) * size); return { up: 20 + 66 * s, pieces: [{ d: dome(r), fill: k === t.amount - 1 ? mid(5, 4, 0.5) : k ? mid(5, 7, 0.6 * s) : mid(3, 5, 0.6) }, { d: dome(r), stroke: { line: [x - r, 0, x + r, 0], stops: [at(0, p(4), 0.6), at(0.5, p(4), 0.25), at(1, p(4), 0.6)] }, width: 2.5 }] } }),
  ] }
}
