const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ')
export const num = (n: number) => n.toLocaleString('en')
/** 3725 as 1:02:05 */
export function time(s: number | null | undefined): string {
  if (s == null) return ''
  s = Math.round(s)
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, x = String(s % 60).padStart(2, '0')
  return h ? `${h}:${String(m).padStart(2, '0')}:${x}` : `${m}:${x}`
}
/** A place in a video to a tenth of a second: 1:02.5 */
export function clock(s: number): string {
  const t = Math.round(Math.max(0, s) * 10)
  return `${time(Math.floor(t / 10))}.${t % 10}`
}
/** What someone typed as a place in a video: 62.5, 1:02.5 or 1:01:02. Null if it isn't one. */
export function place(text: string): number | null {
  const parts = text.trim().split(':')
  if (parts.length > 3 || parts.some(p => !/^\d+(\.\d*)?$/.test(p))) return null
  return parts.reduce((n, p) => n * 60 + Number(p), 0)
}
/** 2019-04-30 as 30 Apr 2019, and only as much as is known. */
export function day(d: string | null | undefined): string {
  if (!d) return ''
  const [y, m, x] = d.slice(0, 10).split('-')
  return [x && +x, m && MONTHS[+m - 1], y].filter(Boolean).join(' ')
}
export function ago(at: number, now = Date.now() / 1000): string {
  const s = Math.max(0, now - at), say = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'} ago`
  return s < 60 ? 'just now' : s < 3600 ? say(Math.floor(s / 60), 'minute') : s < 86400 ? say(Math.floor(s / 3600), 'hour') : say(Math.floor(s / 86400), 'day')
}
/** How the length of a match compares with one's own file, if both are known. A few seconds apart is still the same video, as it is for the server. */
export function lengths(ours: number | null | undefined, theirs: number | null | undefined): { fits: boolean; says: string } | null {
  if (!ours || !theirs) return null
  const d = Math.abs(ours - theirs), n = Math.round(d < 90 ? d : d / 60)
  return d <= 5 ? { fits: true, says: d < 1 ? 'Same length' : 'About the same length' } : { fits: false, says: `${num(n)} ${d < 90 ? 'seconds' : 'minutes'} ${theirs < ours ? 'shorter' : 'longer'}` }
}
export const lines = (h: number | null | undefined) => (h == null ? null : h >= 2000 ? '4K' : `${h}p`)
export const together = (a: string[]) => (a.length < 3 ? a.join(' and ') : a.slice(0, -1).join(', ') + ' and ' + a.at(-1))
export function bytes(n: number): string {
  const units = ['bytes', 'kB', 'MB', 'GB', 'TB', 'PB'], i = n < 1 ? 0 : Math.min(Math.floor(Math.log10(n) / 3), 5), x = n / 1000 ** i
  return `${i && x < 10 ? x.toFixed(1) : Math.round(x)} ${units[i]}`
}
/** What a scan found, in words. */
export function found(f: Partial<Record<'added' | 'changed' | 'moved' | 'missing' | 'returned' | 'waiting' | 'offline', number>>): string {
  const say: [number | undefined, string][] = [[f.added, 'new'], [f.moved, 'moved'], [f.changed, 'changed'], [f.missing, 'gone'], [f.returned, 'back again'], [f.waiting, 'still being written']]
  const out = say.filter(x => x[0]).map(([n, w]) => `${num(n!)} ${w}`)
  if (f.offline) out.push(f.offline === 1 ? 'a folder can’t be reached' : `${f.offline} folders can’t be reached`)
  return out.length ? together(out) : 'nothing new'
}
/** How long something took, precise enough to be proud of. */
export const took = (ms: number): string => (ms < 995 ? `${(Math.max(ms, 10) / 1000).toFixed(2)} s` : ms < 59_950 ? `${(ms / 1000).toFixed(1)} s` : time(ms / 1000) + ' minutes')
/** Up to two initials, from the first and last word of a name. */
export function initials(name: string): string {
  const w = name.trim().split(/\s+/), letter = (x: string) => [...x][0] ?? ''
  return (letter(w[0]) + (w.length > 1 ? letter(w[w.length - 1]) : '')).toUpperCase()
}
const TINTS = ['accent', 'accent2', 'accent3', 'info', 'good'] as const
/** One of the theme's colours for a name, always the same one. */
export function tint(name: string): (typeof TINTS)[number] {
  let n = 0
  for (const c of name) n = (n * 31 + c.codePointAt(0)!) >>> 0
  return TINTS[n % TINTS.length]
}
/** What the trash still means, after what was moved there. */
export const inTrash = (n: number) => `. ${n === 1 ? 'It takes' : 'They take'} up space until you empty it.`
