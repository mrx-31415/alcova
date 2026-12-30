/** Northern lights that move: each curtain is a line seen from below that waves, folds over itself and curls, with light standing up from it. Where it folds
 *  more of it lies in one place, so it is brighter there, as in the sky. Drawn small and stretched, which is cheap and makes it soft. */
import { FIELD, dice } from './backdrop'
/** `rays` from 0, an even glow, to 1. `solid` for clouds, which cover what is behind them; light adds up, but on a white page (`day`) that would show nothing. */
export type Light = { rays: number; solid?: boolean | 'day'; curtains: Curtain[] }
export type Curtain = { foot: number; tall: number; tilt: number; fold: number; much: number; phases: number[]; grain: number[] }
export type Strip = { x: number; y: number; tall: number; see: number }
const TAU = Math.PI * 2, MANY = 130, WIDE = 96, STEP = (FIELD.w + 240) / (MANY - 1), NEAR = WIDE / 2
export function curtain(seed: number, set: Omit<Curtain, 'phases' | 'grain'>): Curtain {
  const r = dice(seed)
  return { ...set, phases: Array.from({ length: 10 }, () => +(r() * TAU).toFixed(3)), grain: Array.from({ length: 64 }, () => +r().toFixed(3)) }
}
/** Smooth noise from a ring of numbers. */
const noise = (ring: number[], at: number) => { const n = ring.length, i = Math.floor(at), f = at - i, s = f * f * (3 - 2 * f), g = (k: number) => ring[((k % n) + n) % n]; return g(i) * (1 - s) + g(i + 1) * s }
/** The curtain at a time in seconds: strips from one end to the other, in units of the field. A narrow screen gets all of it, closer together, and not only a piece from its middle. */
export function strips(c: Curtain, rays: number, time: number, seen: { x: number; w: number } = { x: 0, w: FIELD.w }): Strip[] {
  const p = c.phases, t = time, wide = seen.w / FIELD.w, flat = Math.sqrt(wide)
  const all = Array.from({ length: MANY }, (_, i) => {
    const u = i / (MANY - 1)
    // How much it curls here and now: folds grow, travel along it and go away.
    const curl = c.fold * (0.35 + 0.95 * (0.5 + 0.5 * Math.sin(u * 5.2 - t * 0.11 + p[0])) * (0.6 + 0.4 * Math.sin(t * 0.17 + p[1])))
    const a = u * TAU * 2.7 - t * 0.34 + p[2], b = u * TAU * 5.3 + t * 0.47 + p[3]
    const x = seen.x + wide * (-80 + u * (FIELD.w + 240) + curl * (118 * Math.sin(a) + 34 * Math.sin(b)) + 40 * Math.sin(t * 0.13 + p[4]))
    const y = c.foot + (u - 0.5) * c.tilt + flat * curl * (46 * Math.cos(a) + 15 * Math.cos(b)) + c.fold * (58 * Math.sin(u * 5.4 - t * 0.29 + p[5]) + 22 * Math.sin(u * 12.5 + t * 0.43 + p[6]))
    const glow = 0.5 + 0.5 * Math.sin(u * 8.3 - t * 0.37 + p[7]) * Math.sin(u * 3.1 + t * 0.21 + p[8]), ray = noise(c.grain, u * 64 + t * 0.55) * (0.55 + 0.9 * noise(c.grain, u * 23 - t * 0.35 + 31))
    const light = (1 - rays) * (0.34 + 0.5 * glow) + rays * ray ** 1.4 * (0.45 + 0.55 * glow), ends = Math.sin(Math.PI * u) ** 0.5
    return { x, y, tall: c.tall * (0.55 + 0.6 * light + 0.16 * Math.sin(u * 6.7 + t * 0.31 + p[9])), see: Math.min(0.8, Math.max(0, c.much * wide * light * ends)) }
  })
  // Close together there are more of them, so each is fainter.
  const even = all.map((s, i) => { const gap = Math.abs(all[Math.min(MANY - 1, i + 1)].x - all[Math.max(0, i - 1)].x) / (2 * STEP * wide); return { ...s, see: s.see * Math.min(1.25, Math.max(0.01, gap)) } })
  // At a fold it lies there three times, and would burn out: no place gets more than a bright part of the curtain has.
  const most = c.much * (0.8 + 0.5 * rays) * (NEAR / STEP)
  return even.map(s => { let here = 0; for (const o of even) { const far = Math.abs(o.x - s.x); if (far < NEAR) here += o.see * (1 - far / NEAR) } return here > most ? { ...s, see: (s.see * most) / here } : s })
}
/** A theme's colour, #rgb or #rrggbb, with some of it seen. Anything else is not drawn: a canvas refuses it with an error, which would stop the page. */
export function clear(colour: string, see: number): string {
  if (!/^#[0-9a-f]{3,8}$/i.test(colour.trim())) return '#00000000'
  const c = colour.trim(), long = c.length < 6 ? c.replace(/[0-9a-f]/gi, '$&$&') : c
  return long.slice(0, 7) + Math.round(see * 255).toString(16).padStart(2, '0')
}
/** One strip, soft at its sides: brightest a little above its foot, and gone at the top. */
export function strip(low: string, middle: string, high: string): HTMLCanvasElement {
  const c = document.createElement('canvas'), w = (c.width = 32), h = (c.height = 128), g = c.getContext('2d')
  if (!g) return c
  const up = g.createLinearGradient(0, h, 0, 0), side = g.createLinearGradient(0, 0, w, 0)
  for (const [at, colour, see] of [[0, low, 0], [0.05, low, 0.35], [0.12, low, 0.95], [0.18, low, 1], [0.32, low, 0.62], [0.52, middle, 0.42], [0.76, high, 0.26], [1, high, 0]] as const) up.addColorStop(at, clear(colour, see))
  g.fillStyle = up; g.fillRect(0, 0, w, h)
  for (let i = 0; i <= 8; i++) side.addColorStop(i / 8, `rgba(0,0,0,${(Math.sin((i / 8) * Math.PI) ** 2).toFixed(3)})`)
  g.globalCompositeOperation = 'destination-in'; g.fillStyle = side; g.fillRect(0, 0, w, h)
  return c
}
/** How long to wait between two pictures, in ms, when the page is ready for more this long after one: a device without a graphics card gets fewer, and has most of its time for the rest. */
export const pace = (cost: number) => Math.min(250, Math.max(40, cost * 4 - 40))
export function paint(g: CanvasRenderingContext2D, l: Light, look: CanvasImageSource, seen: { x: number; y: number; w: number; h: number }, time: number, day = false) {
  const k = g.canvas.width / seen.w
  g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, g.canvas.width, g.canvas.height); g.setTransform(k, 0, 0, k, -seen.x * k, -seen.y * k)
  g.globalCompositeOperation = l.solid === true || (l.solid && day) ? 'source-over' : 'lighter'
  for (const c of l.curtains) for (const s of strips(c, l.rays, time, seen)) { g.globalAlpha = s.see; g.drawImage(look, s.x - WIDE / 2, s.y - s.tall * 0.86, WIDE, s.tall) }
}
