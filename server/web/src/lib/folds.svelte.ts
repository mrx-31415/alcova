/** Which parts of the filter panel are open. This device remembers it. */
const KEY = 'alcova-open'
const read = (): string[] => { try { const l = JSON.parse(localStorage[KEY] ?? '[]'); return Array.isArray(l) ? l : [] } catch { return [] } }
let open = $state.raw(read())
export const isOpen = (name: string) => open.includes(name)
export function fold(name: string, on: boolean) {
  if (on === isOpen(name)) return
  open = on ? [...open, name] : open.filter(n => n !== name)
  try { localStorage[KEY] = JSON.stringify(open) } catch { /* a full or closed store only forgets it */ }
}
