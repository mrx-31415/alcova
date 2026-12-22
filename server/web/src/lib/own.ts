/** Your own themes as they are kept on this device: files under short names of their own. */
export type Kept = { id: string; text: string }
const MOST = 60
/** What is stored, without anything that isn't a theme's place; `old` is the single file earlier versions kept. */
export function unpack(stored: string | null | undefined, old?: string | null): Kept[] {
  let all: unknown = null
  try { all = JSON.parse(stored ?? 'null') } catch { /* then there are none */ }
  if (!Array.isArray(all)) return old ? [{ id: 't1', text: old }] : []
  const seen = new Set<string>()
  return all.filter((x): x is Kept => !!x && typeof x.id === 'string' && /^[a-z0-9]{1,24}$/.test(x.id) && typeof x.text === 'string' && !seen.has(x.id) && !!seen.add(x.id)).slice(0, MOST).map(({ id, text }) => ({ id, text }))
}
/** With this file kept: in place of the one it changes, or as a new one at the end. Null when there is no room. */
export function withFile(list: Kept[], text: string, id?: string | null): { list: Kept[]; id: string } | null {
  if (id && list.some(x => x.id === id)) return { list: list.map(x => (x.id === id ? { id, text } : x)), id }
  if (list.length >= MOST) return null
  const next = 't' + (1 + Math.max(0, ...list.map(x => Number(/^t(\d+)$/.exec(x.id)?.[1] ?? 0))))
  return { list: [...list, { id: next, text }], id: next }
}
