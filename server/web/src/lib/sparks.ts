/** Where in a video someone gave sparks: those close together are one mark, which says how many. */
export type Spot = { seconds: number; n: number; /** Its first spark, once it is saved: what the picture is asked by */ id?: number; /** Who they were for, where someone was named */ who: number[] }
export function spots(all: { seconds?: number | null; id?: number; performer?: number | null }[], length: number): Spot[] {
  const near = Math.max(3, length / 150), out: (Spot & { last: number })[] = []
  for (const { seconds: t, id, performer } of all.flatMap(s => (s.seconds == null ? [] : [{ ...s, seconds: s.seconds }])).sort((a, b) => a.seconds - b.seconds)) {
    let p = out.at(-1)
    if (p && t - p.last <= near) { p.n++; p.last = t } else out.push((p = { seconds: t, n: 1, last: t, id, who: [] }))
    if (performer != null && !p.who.includes(performer)) p.who.push(performer)
  }
  return out.map(({ last: _, ...s }) => s)
}
/** Whether two presses are about the same: a little later in the same part, and not after going elsewhere in the video. */
export const together = (a: number | null, b: number | null) => a == null || b == null ? a === b : Math.abs(a - b) <= 15
/** The mark under the pointer, as far to a side as `reach` seconds. */
export const at = <T extends { seconds: number }>(all: T[], t: number, reach: number): T | undefined => all.filter(s => Math.abs(s.seconds - t) <= reach).sort((a, b) => Math.abs(a.seconds - t) - Math.abs(b.seconds - t))[0]
/** To see what it was for, the video starts a little before. */
export const before = (s: { seconds: number }) => Math.max(0, s.seconds - 3)
