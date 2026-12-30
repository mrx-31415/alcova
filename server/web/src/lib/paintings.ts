/** Backdrops that are paintings (../backdrops), each in a dark and a light version and in layers that move apart as the page scrolls.
 *  A layer is the same painting below a ridge, so it fits exactly at rest, and it only moves up, over what is behind it: nothing that wasn't painted
 *  shows. Leaves, trunks and branches were painted on their own and cut out. What moves by itself, lights and sparks, lies between them. */
import { dice, round, stars } from './backdrop'
import { curtain } from './lights'
import { H, W, down, type Plane, type Scene } from './pieces'
/** They are 1536 wide and 1024 high, with some more at the foot for what moves up. */
const K = W / 1536, top = -(1024 * K - H) / 2
const layer = (picture: string, up: number): Plane => ({ up, pieces: [], picture, box: [0, top, W, 1130 * K] })
/** One that also goes sideways is a little larger, so that its ends stay out of sight. */
const wide = (picture: string, up: number, side: number): Plane => ({ up, side, pieces: [], picture, box: [-64, -80, 1728, 1271] })
/** A brighter copy of a part of the painting, from corner to corner, that comes and goes: as a fire does, or slower. */
const glow = (flickers: 'fire' | 'slow', up: number, x0: number, y0: number, x1: number, y1: number): Plane => ({ up, pieces: [], picture: 'fire', box: [x0 * K, top + y0 * K, (x1 - x0) * K, (y1 - y0) * K], flickers })
const sparks = (kind: 'rise' | 'drift', up: number): Plane => ({ up, pieces: [], sparks: kind })
const slopes = () => [layer('far', 6), layer('mid', 30), layer('near', 62)], shore = (far = 14) => [layer('far', far), layer('near', far + 44)]
const lights = (rays: number, solid: boolean, curtains: ReturnType<typeof curtain>[], colours: string[]): Plane => ({ up: 16, pieces: [], light: { rays, solid, curtains, colours } })
/** Northern lights, and clouds at sunrise, behind the same snowy hills. */
const polar = () => lights(0.1, false, [0, 1].map(k => curtain(703 + k * 17, { foot: 370 + 170 * k, tall: 340 + 80 * k, tilt: [60, -70][k], fold: 1, much: 0.18 + 0.05 * k })), ['var(--accent2)', 'var(--accent)', 'var(--accent3)'])
const clouds = () => lights(0, true, [0, 1, 2].map(k => { const r = dice(411 + k * 17); return curtain(411 + k * 17, { foot: 240 + 150 * k, tall: Math.round(230 + 50 * r()), tilt: Math.round((k % 2 ? -1 : 1) * (18 + r() * 24)), fold: 0.5, much: 0.3 }) }), ['var(--cloud1)', 'var(--cloud2)', 'var(--cloud3)'])
/** The points and lines of the constellation (backdrop.ts), the longer ones fainter; the clouds hide the low ones. */
const constellation = (): Plane => {
  const { dots, lines } = stars(), faint = (k: number) => lines.filter(l => Math.min(4, Math.floor(l.near * 5)) === k).map(l => l.d).join('')
  return { up: 18, pieces: [...[0, 1, 2, 3, 4].map(k => ({ d: faint(k), stroke: `color-mix(in oklab,var(--join) ${10 + 20 * k}%,transparent)`, width: 1.1 })), { d: dots.map(d => round(d.x, d.y, d.r)).join(''), fill: 'var(--star)' }] }
}
/** The floor of the eighties: lines that meet at the horizon, under the sun. */
const grid = (): Plane => ({ up: 24, pieces: [
  { d: Array.from({ length: 81 }, (_, i) => `M${894 + (i - 40) * 22} 650L${894 + (i - 40) * 235} 1300`).join(''), width: 1.5, stroke: down(650, 1050, [[0, 'var(--accent)', 1.1], [1, 'var(--accent2)', 1.7]]) },
  { d: Array.from({ length: 19 }, (_, i) => `M-100 ${(650 + 460 * (i / 18) ** 2.3).toFixed(1)}H1700`).join(''), width: 1.6, stroke: { line: [0, 650, W, 651], stops: [[0, 'var(--accent2)', 0.9], [0.56, 'var(--accent)', 2], [1, 'var(--accent2)', 0.9]] } },
] })
/** The part a narrow screen shows, and the layers from far to near. */
const PAINTINGS: Record<string, [focus: number, planes: () => Plane[]]> = {
  fells: [1075, () => { const [far, ...hills] = slopes(); return [far, polar(), ...hills] }],
  daybreak: [1075, () => { const [far, ...hills] = slopes(); return [far, clouds(), ...hills] }],
  cloudsea: [1050, () => [layer('far', 4), constellation(), layer('mid', 44), layer('near', 84)]],
  crescent: [420, () => [layer('far', 26)]], pavilion: [1075, slopes], slab: [1075, slopes], ink: [1075, slopes], sands: [1075, slopes], cloudbanks: [1075, slopes], peak: [640, slopes], patina: [900, slopes],
  giza: [1150, () => [layer('far', 0), layer('mid', 26), layer('near', 74)]],
  onyx: [1000, () => [layer('far', 6), layer('mid', 24), layer('near', 46), layer('close', 74)]], lapis: [1000, slopes],
  shallows: [1050, () => [layer('far', 40), glow('slow', 40, 500, 0, 1536, 760)]],
  thicket: [860, () => [layer('far', 6), layer('mid', 36), wide('near', 70, 18)]],
  woods: [700, () => [layer('far', 6), wide('mid', 14, -26), sparks('drift', 20), wide('near', 26, 44)]],
  volcano: [1075, () => [layer('far', 6), glow('fire', 6, 752, 330, 1432, 850), sparks('rise', 6), layer('mid', 30), layer('near', 62)]],
  coals: [1110, () => [layer('far', 20), glow('fire', 20, 700, 300, 1536, 1100)]],
  cherry: [1200, () => [layer('far', 8), wide('near', 52, -16)]],
  synthwave: [1000, () => [layer('far', 6), layer('near', 16), layer('mid', 24), grid()]],
  ringed: [700, () => [layer('far', 26)]],
  nucleus: [1110, () => [layer('far', 26), glow('slow', 26, 560, 120, 1500, 900)]], stained: [1110, () => [layer('far', 26), glow('slow', 26, 560, 60, 1500, 960)]],
  coast: [1110, slopes], ash: [1070, shore], whale: [1110, () => shore(20)], torii: [1110, shore], spire: [1110, shore], reef: [1110, () => [layer('far', 20)]], library: [1110, () => [layer('far', 20)]],
}
/** There is one of each, so only how strong it is, how much it moves and which way round can be set. */
export const PAINTED = Object.keys(PAINTINGS)
export const paintings: Record<string, () => Scene> = Object.fromEntries(Object.entries(PAINTINGS).map(([k, [focus, planes]]) => [k, () => ({ focus, planes: planes() })]))
const FILES = import.meta.glob<string>('../backdrops/*.webp', { eager: true, query: '?url&no-inline', import: 'default' })
/** Where a layer is, for a dark or a light page; `small` is the whole of it for the chooser. */
export const file = (kind: string, layer: string, mode: 'dark' | 'light') => FILES[`../backdrops/${kind === 'daybreak' && layer !== 'small' ? 'fells' : kind}-${mode}${layer === 'far' ? '' : '-' + layer}.webp`]
