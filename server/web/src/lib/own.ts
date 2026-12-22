/** Your own themes as they are kept on this device: files under short names of their own. */
/** `from` is its name in the shared list, while it is still as it was shared. */
export type Kept = { id: string; text: string; from?: string }
const MOST = 60, PLACE = /^[a-z0-9-]{1,40}$/
/** What is stored, without anything that isn't a theme's place; `old` is the single file earlier versions kept. */
export function unpack(stored: string | null | undefined, old?: string | null): Kept[] {
  let all: unknown = null
  try { all = JSON.parse(stored ?? 'null') } catch { /* then there are none */ }
  if (!Array.isArray(all)) return old ? [{ id: 't1', text: old }] : []
  const seen = new Set<string>()
  return all.filter((x): x is Kept => !!x && typeof x.id === 'string' && /^[a-z0-9]{1,24}$/.test(x.id) && typeof x.text === 'string' && !seen.has(x.id) && !!seen.add(x.id)).slice(0, MOST).map(({ id, text, from }) => (typeof from === 'string' && PLACE.test(from) ? { id, text, from } : { id, text }))
}
/** With this file kept: in place of the one it changes, or as a new one at the end. Null when there is no room. */
export function withFile(list: Kept[], text: string, id?: string | null, from?: string): { list: Kept[]; id: string } | null {
  const one = (id: string): Kept => (from ? { id, text, from } : { id, text })
  if (id && list.some(x => x.id === id)) return { list: list.map(x => (x.id === id ? one(id) : x)), id }
  if (list.length >= MOST) return null
  const next = 't' + (1 + Math.max(0, ...list.map(x => Number(/^t(\d+)$/.exec(x.id)?.[1] ?? 0))))
  return { list: [...list, one(next)], id: next }
}
/** A shared theme's file, with who shared it written in: the list knows that, the file needn't. */
export function signed(file: string, by: string): string {
  const [head, ...rest] = file.split(/^(?=\[)/m), who = by.replace(/["\\\n]/g, '').slice(0, 40)
  return head.replace(/^by\s*=.*\n?/gm, '').replace(/^(name\s*=.*)$/m, (_, name: string) => `${name}\nby = "${who}"`) + rest.join('')
}
const REPO = 'https://github.com/mrx-31415/alcova-themes'
/** The form that shares a theme, filled in. Nothing is sent before the person presses its button there. */
export const shareAt = (name: string, file: string) => `${REPO}/issues/new?${new URLSearchParams({ template: 'theme.yml', title: `Theme: ${name}`, theme: file.trim() })}`
