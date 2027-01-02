/** Where in a video someone gave sparks: those close together are one mark, which says how many. */
export type Spot = { seconds: number; n: number }
export function spots(all: { seconds?: number | null }[], length: number): Spot[] {
  const near = Math.max(3, length / 150), out: (Spot & { last: number })[] = []
  for (const t of all.map(s => s.seconds).filter(t => t != null).sort((a, b) => a - b)) {
    const was = out.at(-1)
    if (was && t - was.last <= near) { was.n++; was.last = t } else out.push({ seconds: t, n: 1, last: t })
  }
  return out.map(({ seconds, n }) => ({ seconds, n }))
}
/** Whether two presses are about the same: a little later in the same part, and not after going elsewhere in the video. */
export const together = (a: number | null, b: number | null) => a == null || b == null ? a === b : Math.abs(a - b) <= 15
/** The mark under the pointer, as far to a side as `reach` seconds. */
export const at = (all: Spot[], t: number, reach: number): Spot | undefined => all.filter(s => Math.abs(s.seconds - t) <= reach).sort((a, b) => Math.abs(a.seconds - t) - Math.abs(b.seconds - t))[0]
/** To see what it was for, the video starts a little before. */
export const before = (s: Spot) => Math.max(0, s.seconds - 3)
