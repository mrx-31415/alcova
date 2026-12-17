export type Named = { id: number; name: string }
export type Kind = 'tags' | 'performers' | 'studio'
export type Card = { id: number; title: string | null; date: string | null; rating: number | null; duration: number | null; height: number | null
  play_count: number; marker_count: number; thumb: string; has_preview: boolean; studio: Named | null; performers: Named[]; missing: boolean }
/** The chosen scenes, or with `all`, everything the query matches apart from them. */
export type Selection = { all: boolean; ids: Set<number> }
export type Page = { total: number; offset: number; cached: boolean; took_ms: number; items: Card[] }
export type Scene = { id: number; title: string | null; date: string | null; rating: number | null; path: string | null; duration: number | null; details: string | null
  studio: Named | null; tags: Named[]; performers: Named[]; markers: { id: number; title: string; seconds: number; end_seconds: number | null }[]
  file: { width: number; height: number; video_codec: string; audio_codec: string | null; size: number; missing: boolean } }
export type Job = { id: number; kind: string; owner: string; lane: string; state: string; progress: number | null; message: string | null; error: string | null; started_at: number; finished_at: number | null }
export type Jobs = { running: Job[]; queued: { kind: string; owner: string; lane: string; count: number; paused: boolean }[]; recent: Job[]; bulk_done: { kind: string; done: number }[]; bulk_failed: { kind: string; count: number; error: string | null }[] }

export async function api<T>(path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  const r = await fetch('/api/v1' + path, body === undefined ? { signal } : { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), signal })
  if (!r.ok) throw new Error((await r.json().catch(() => null))?.error ?? `${r.status} ${r.statusText}`)
  return r.status === 204 ? (undefined as T) : r.json()
}

/** One chip in the filter bar. The whole view state lives in the URL, so it can be bookmarked. */
export type Chip = { kind: Kind; id: number; name?: string; not?: boolean }
export type View = { q: string; chips: Chip[]; rating: number; minutes: number; height: number; unplayed: boolean; sort: string; desc: boolean; seed: number }
export const blank: View = { q: '', chips: [], rating: 0, minutes: 0, height: 0, unplayed: false, sort: 'created_at', desc: true, seed: 1 }

export function toHash(v: View): string {
  const changed = Object.fromEntries(Object.entries({ ...v, chips: v.chips.map(({ kind, id, not }) => ({ kind, id, not })) }).filter(([k, x]) => JSON.stringify(x) !== JSON.stringify(blank[k as keyof View])))
  return Object.keys(changed).length ? '#' + encodeURIComponent(JSON.stringify(changed)) : '#'
}
export function fromHash(): View {
  try { return { ...blank, ...JSON.parse(decodeURIComponent(location.hash.slice(1)) || '{}') } } catch { return { ...blank } }
}
export function toQuery(v: View) {
  const all: unknown[] = v.chips.map(c => {
    const f = { field: c.kind, op: 'any', value: [c.id], children: true }
    return c.not ? { not: f } : f
  })
  if (v.rating) all.push({ field: 'rating', op: 'gte', value: v.rating * 20 })
  if (v.minutes) all.push({ field: 'duration', op: 'gte', value: v.minutes * 60 })
  if (v.height) all.push({ field: 'height', op: 'gte', value: v.height })
  if (v.unplayed) all.push({ field: 'play_count', op: 'eq', value: 0 })
  return { filter: { all }, q: v.q, sort: v.sort, desc: v.desc, seed: v.seed }
}
export function time(s: number | null): string {
  if (s == null) return ''
  const t = Math.round(s), h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, x = String(t % 60).padStart(2, '0')
  return h ? `${h}:${String(m).padStart(2, '0')}:${x}` : `${m}:${x}`
}
