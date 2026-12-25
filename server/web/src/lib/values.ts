/** Custom fields as people type them. */
export type Value = string | number | null
export type Row = { /** The name it has now; empty for a new one */ was: string; name: string; text: string; /** Its value as it came */ old: Value }
/** Written the way numbers are, and kept exactly: "007", "1e3", "1.50" and longer than fits stay text. */
export const numeric = (t: string) => /^-?(0|[1-9]\d*)(\.\d+)?$/.test(t) && String(+t) === t
export const shown = (v: Value) => (v == null ? '' : String(v))
/** What was typed as the value to keep. A text that looks like a number stays text if it was text before. */
export const typed = (t: string, old: Value, fresh: boolean): Value => { const x = t.trim(); return !x ? null : (fresh || typeof old === 'number') && numeric(x) ? +x : x }
/** What changed, by name: nothing for a field that goes. Another name is the old one gone and a new one. */
export function changed(before: { field: string; value?: unknown }[], rows: Row[]): Record<string, Value> {
  const out: Record<string, Value> = {}, same = (r: Row) => r.was !== '' && r.name.trim() === r.was
  // One that was empty already is only gone when its row is.
  for (const b of before) if (!rows.some(r => same(r) && b.field === r.was && (r.text.trim() || r.old === null))) out[b.field] = null
  for (const r of rows) {
    const name = r.name.trim()
    if (!name || !r.text.trim() || (same(r) && r.text === shown(r.old))) continue
    // Renamed, the value is still what it was.
    out[name] = r.was && r.text === shown(r.old) ? r.old : typed(r.text, r.old, !r.was)
  }
  return out
}
/** Why it can't be saved as it is, if so. */
export function trouble(rows: Row[]): string {
  const names = rows.filter(r => r.name.trim() || r.text.trim()).map(r => r.name.trim())
  if (names.some(n => !n)) return 'Give every field a name'
  // Two that were there already, told apart by a capital only, may stay.
  const twice = names.find((n, i) => names.indexOf(n) !== i) ?? rows.find(r => !r.was && r.name.trim() && names.filter(n => n.toLowerCase() === r.name.trim().toLowerCase()).length > 1)?.name.trim()
  return twice ? `“${twice}” is there twice` : ''
}
/** A web address, to open. */
export const link = (v: unknown) => (typeof v === 'string' && /^https?:\/\/\S+$/.test(v) ? v : null)
