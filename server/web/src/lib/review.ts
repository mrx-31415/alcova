/** How a found scene compares with the file, field by field. */
export type Mark = 'same' | 'close' | 'other' | 'unknown'

/** Lengths within a second are the same file; within five, the same scene cut a little differently. */
export function lengths(ours: number | null | undefined, theirs: number | null | undefined): { mark: Mark; note: string } {
  if (!ours || theirs == null) return { mark: 'unknown', note: '' }
  const d = Math.abs(ours - theirs)
  if (d <= 1) return { mark: 'same', note: '' }
  if (d <= 5) return { mark: 'close', note: `${Math.round(d)} s apart` }
  return { mark: 'other', note: d < 90 ? `${Math.round(d)} s ${theirs > ours ? 'longer' : 'shorter'}` : `${Math.round(d / 60)} min ${theirs > ours ? 'longer' : 'shorter'}` }
}

const words = (s: string) => s.toLowerCase().replace(/\.[a-z0-9]{2,4}$/, '').split(/[^\p{L}\p{N}]+/u).filter(w => w.length > 1)
/** Whether the file's name says the same as a title. */
export function names(file: string, title: string | null | undefined): Mark {
  if (!title) return 'unknown'
  const a = words(file), b = words(title)
  if (!b.length) return 'unknown'
  if (a.join(' ') === b.join(' ')) return 'same'
  return b.filter(w => a.includes(w)).length * 2 >= b.length ? 'close' : 'other'
}
