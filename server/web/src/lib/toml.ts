/** TOML as coloured HTML, line by line: comments, sections, keys, text, numbers and yes/no. Anything it doesn't know stays plain. */
const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
const span = (k: string, s: string) => `<span class="t-${k}">${esc(s)}</span>`
function value(v: string): string {
  let out = '', i = 0
  while (i < v.length) {
    const rest = v.slice(i)
    const m = /^("(?:[^"\\]|\\.)*"?|'[^']*'?)/.exec(rest) ?? null
    if (m) { out += span('str', m[0]); i += m[0].length; continue }
    if (rest[0] === '#') { out += span('com', rest); break }
    const n = /^(true|false)\b/.exec(rest) ?? /^[+-]?(\d[\d_]*(\.\d+)?([eE][+-]?\d+)?|inf|nan)\b/.exec(rest)
    if (n && !/[\w.]/.test(v[i - 1] ?? '')) { out += span(n[1] === 'true' || n[1] === 'false' ? 'bool' : 'num', n[0]); i += n[0].length; continue }
    out += esc(rest[0]); i++
  }
  return out
}
export function highlight(text: string): string {
  return text.split('\n').map(line => {
    const lead = /^\s*/.exec(line)![0], body = line.slice(lead.length)
    if (body.startsWith('#')) return lead + span('com', body)
    const sec = /^(\[\[?[^\]]*\]\]?)(.*)$/.exec(body)
    if (sec) return lead + span('sec', sec[1]) + value(sec[2])
    const kv = /^((?:"[^"]*"|'[^']*'|[\w.-]+)(?:\s*\.\s*(?:"[^"]*"|[\w-]+))*)(\s*=)(.*)$/.exec(body)
    if (kv) return lead + span('key', kv[1]) + esc(kv[2]) + value(kv[3])
    return lead + value(body)
  }).join('\n')
}
