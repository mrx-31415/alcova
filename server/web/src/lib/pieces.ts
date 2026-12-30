/** What the backdrops with depth are drawn with: planes of pieces, in shares of the theme's colours. */
import { FIELD, dice, round } from './backdrop'
import type { Light } from './lights'
import type { Tune } from './tune'
/** Where along the fade, the colour, and how much of it shows as a share of --lit, which is --deep at the strength set; without the last it is solid. */
export type Stop = [at: number, colour: string, see?: number]
/** Straight, from one point to another (in shares of the shape with `own`), or round. */
export type Fade = { stops: Stop[]; line?: [number, number, number, number]; own?: boolean; round?: [number, number, number] }
export type Piece = { d: string; fill?: string | Fade; stroke?: string | Fade; width?: number; sunk?: boolean; /** Shapes inside others are holes. */ holes?: boolean }
/** How far it goes over a long scroll: up and sideways in pixels, or turning in degrees about a point of the field. */
export type Plane = { up: number; side?: number; turn?: number; about?: [number, number]; /** How far out of focus, in points of the field. */ soft?: number; pieces: Piece[]; light?: Light & { colours: string[] }
  /** Or a layer of a painting: which (paintings.ts), where it lies on the field, and whether it comes and goes like the light of a fire, or slower. */
  picture?: string; box?: [x: number, y: number, w: number, h: number]; flickers?: 'fire' | 'slow'
  /** Or a few glowing specks: rising from a fire, or adrift. */
  sparks?: 'rise' | 'drift' }
/** `focus` is the part a narrow screen shows: how far from the left. */
export type Scene = { focus: number; planes: Plane[] }

export const { w: W, h: H } = FIELD, TAU = Math.PI * 2, ALL = 'M-100 -100H1700V1200H-100z'
const ACCENTS = ['var(--accent)', 'var(--accent2)', 'var(--accent3)']
export type Set = Required<Tune>
export const colours = (t: Set) => [0, 1, 2].map(i => ACCENTS[(i + t.colour - 1) % 3])
/** Drawing 0 has the numbers chosen by hand; the others get some within what looks good. */
export const vary = (t: Set, salt: number) => { const r = dice(t.draw * 7919 + salt); return (hand: number, low: number, high: number) => { const v = low + r() * (high - low); return t.draw ? v : hand } }

export const solid = (colour: string, much: number) => `color-mix(in oklab,${colour} min(100%,calc(var(--lit) * ${much.toFixed(2)})),var(--bg))`
export const glow = (x: number, y: number, r: number, stops: Stop[]): Piece => ({ d: round(x, y, r), fill: { round: [x, y, r], stops } })
export const path = (points: (readonly [number, number])[]) => 'M' + points.map(([x, y]) => `${+x.toFixed(1)} ${+y.toFixed(1)}`).join('L')
/** A colour that lets what is behind it through. */
export const air = (colour: string, much: number) => `color-mix(in oklab,${colour} ${Math.round(much)}%,transparent)`
/** The furthest plane: the whole field, from top to bottom. */
export const back = (stops: Stop[], up = 0): Plane => ({ up, pieces: [{ d: ALL, fill: { line: [0, 0, 0, H], stops } }] })
export const down = (from: number, to: number, stops: Stop[]): Fade => ({ line: [0, from, 0, to], stops })
export const f = (n: number) => n.toFixed(1)
export type P = readonly [number, number]
/** Haze in the page's own colour, to put last over a scene that would draw the eye. Less of it when set stronger. */
export const haze = (much: number): Piece => ({ d: ALL, fill: `color-mix(in oklab,var(--bg) min(90%,calc(${much}% / var(--much,1))),transparent)` })
