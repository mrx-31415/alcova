import type { Schemas } from './api'
/** The original and the sharper one, to show together. `old`: the original is in use. `fresh`: it was just made, so it wipes in. */
export type Pair = { before: string; after: string; old: boolean; fresh: boolean }
export const bothOf = (o: Schemas['BetterOne'] | null, fresh = false): Pair | null =>
  o?.src && o.original ? { before: `/api/v1/pictures/${o.original}`, after: o.src, old: o.state === 'ready', fresh } : null
