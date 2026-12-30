import { PAINTED } from './paintings'
/** How a backdrop with depth is set: whole numbers and a yes or no, so that a theme file can hold it. What isn't given is as we made it. */
export type Tune = { /** Another drawing; 0 is ours. */ draw?: number; /** How many, such as ridges. */ amount?: number; /** A trait of its own, such as their height, in percent. */ shape?: number; /** Which accent leads. */ colour?: number; strength?: number; movement?: number; mirrored?: boolean }
type Range = readonly [least: number, most: number]
/** What a file may say. The amount and shape of one backdrop are kept to what suits it when it is drawn. */
export const RANGES = { draw: [0, 99999], amount: [1, 50], shape: [0, 300], colour: [1, 3], strength: [30, 150], movement: [0, 200] } as const satisfies Record<string, Range>
export type Numbered = keyof typeof RANGES
type Knob = { name: string; range: Range; ours: number }
export const KNOBS: Record<string, { amount: Knob; shape: Knob }> = {
  aurora: { amount: { name: 'Curtains', range: [1, 5], ours: 2 }, shape: { name: 'Rays', range: [0, 100], ours: 10 } },
  sunrise: { amount: { name: 'Clouds', range: [1, 7], ours: 4 }, shape: { name: 'Thickness', range: [40, 220], ours: 100 } },
  stems: { amount: { name: 'Stems', range: [2, 10], ours: 6 }, shape: { name: 'Mist', range: [0, 200], ours: 100 } },
  arcade: { amount: { name: 'Arches', range: [2, 6], ours: 3 }, shape: { name: 'Size of the sun', range: [40, 170], ours: 100 } },
  leaves: { amount: { name: 'Stems', range: [3, 15], ours: 15 }, shape: { name: 'Size', range: [50, 140], ours: 100 } },
  dunes: { amount: { name: 'Dunes', range: [2, 9], ours: 5 }, shape: { name: 'Height', range: [20, 180], ours: 100 } },
  embers: { amount: { name: 'Sparks', range: [1, 50], ours: 21 }, shape: { name: 'Flames', range: [30, 180], ours: 100 } },
  marble: { amount: { name: 'Veins', range: [1, 10], ours: 5 }, shape: { name: 'Roughness', range: [20, 200], ours: 100 } },
  slabs: { amount: { name: 'Slabs', range: [1, 14], ours: 8 }, shape: { name: 'Height', range: [30, 140], ours: 100 } },
  moons: { amount: { name: 'Moons', range: [1, 11], ours: 7 }, shape: { name: 'Size', range: [50, 140], ours: 100 } },
  planets: { amount: { name: 'Planets', range: [1, 6], ours: 6 }, shape: { name: 'Size', range: [40, 170], ours: 100 } },
  city: { amount: { name: 'Rows', range: [1, 3], ours: 3 }, shape: { name: 'Height', range: [30, 160], ours: 100 } },
  retro: { amount: { name: 'Slices', range: [2, 12], ours: 8 }, shape: { name: 'Mountains', range: [10, 180], ours: 100 } },
  clouds: { amount: { name: 'Layers', range: [2, 10], ours: 6 }, shape: { name: 'Size', range: [50, 160], ours: 100 } },
  cogs: { amount: { name: 'Cogs', range: [1, 10], ours: 6 }, shape: { name: 'Size', range: [60, 140], ours: 100 } },
  threads: { amount: { name: 'Threads', range: [8, 50], ours: 44 }, shape: { name: 'Twist', range: [20, 220], ours: 100 } },
  window: { amount: { name: 'Steps', range: [1, 7], ours: 2 }, shape: { name: 'Stars', range: [40, 200], ours: 90 } },
  arches: { amount: { name: 'Arches', range: [3, 14], ours: 8 }, shape: { name: 'Spacing', range: [50, 200], ours: 100 } },
  ridgelines: { amount: { name: 'Ridges', range: [2, 10], ours: 6 }, shape: { name: 'Height', range: [30, 200], ours: 100 } },
  swell: { amount: { name: 'Waves', range: [3, 14], ours: 7 }, shape: { name: 'Wave height', range: [20, 220], ours: 100 } },
  prism: { amount: { name: 'Panes', range: [2, 14], ours: 7 }, shape: { name: 'Tint', range: [0, 300], ours: 100 } },
  spiral: { amount: { name: 'Arms', range: [1, 6], ours: 2 }, shape: { name: 'Winding', range: [0, 250], ours: 100 } },
  contours: { amount: { name: 'Lines', range: [8, 46], ours: 26 }, shape: { name: 'Size of the land', range: [60, 180], ours: 100 } },
  flame: { amount: { name: 'Flames', range: [2, 7], ours: 5 }, shape: { name: 'Height', range: [50, 130], ours: 100 } },
  redsun: { amount: { name: 'Hills', range: [2, 5], ours: 3 }, shape: { name: 'Size of the sun', range: [50, 150], ours: 100 } },
  fan: { amount: { name: 'Arches', range: [2, 7], ours: 4 }, shape: { name: 'Size', range: [60, 140], ours: 100 } },
  pyramid: { amount: { name: 'Pyramids', range: [1, 3], ours: 2 }, shape: { name: 'Dust', range: [0, 160], ours: 100 } },
}
const within = (x: number, [least, most]: Range) => Math.min(most, Math.max(least, x))
const ours = (kind: string): Required<Tune> => ({ draw: 0, amount: KNOBS[kind]?.amount.ours ?? 1, shape: KNOBS[kind]?.shape.ours ?? 100, colour: 1, strength: 100, movement: 100, mirrored: false })
/** Every setting of this backdrop, each within what suits it. */
export function full(kind: string, t: Tune = {}): Required<Tune> {
  const all = { ...ours(kind), ...t }, knobs = KNOBS[kind]
  return knobs ? { ...all, amount: within(all.amount, knobs.amount.range), shape: within(all.shape, knobs.shape.range) } : all
}
/** Only what differs from ours, which is what is kept. */
export function slim(kind: string, t: Tune): Tune {
  const plain = ours(kind)
  return Object.fromEntries(Object.entries(t).filter(([k, x]) => x !== undefined && x !== plain[k as keyof Tune]))
}
/** One setting from a file or from what is stored: the value if it is one, or what it can be. */
export function setting(key: string, x: unknown): { ok: Tune } | { needs: string } | null {
  if (key === 'mirrored') return typeof x === 'boolean' ? { ok: { mirrored: x } } : { needs: 'is true or false' }
  if (!Object.hasOwn(RANGES, key)) return null
  const [least, most] = RANGES[key as Numbered]
  return Number.isInteger(x) && (x as number) >= least && (x as number) <= most ? { ok: { [key]: x } } : { needs: `needs a whole number from ${least} to ${most}` }
}
/** What this device keeps for each backdrop, without anything that isn't a setting. */
export function unpackTunes(stored: string | null | undefined): Record<string, Tune> {
  let all: unknown = null
  try { all = JSON.parse(stored ?? 'null') } catch { /* then there are none */ }
  const out: Record<string, Tune> = {}
  for (const kind of [...Object.keys(KNOBS), ...PAINTED]) {
    const t = (all as Record<string, unknown> | null)?.[kind]
    if (t && typeof t === 'object') out[kind] = Object.assign({}, ...Object.entries(t).map(([k, x]) => { const s = setting(k, x); return s && 'ok' in s ? s.ok : {} }))
  }
  return out
}
