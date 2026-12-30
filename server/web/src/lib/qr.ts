/** A QR code of a short text, such as this server's address: rows of dark (true) and light squares, without the light edge
 *  it needs around it. Null if the text is too long. Only what an address needs: bytes, versions 1 to 5, the lowest correction. */
const DATA = [19, 34, 55, 80, 108], CHECK = [7, 10, 15, 20, 26]
const MASKS: ((r: number, c: number) => boolean)[] = [(r, c) => (r + c) % 2 === 0, r => r % 2 === 0, (_, c) => c % 3 === 0, (r, c) => (r + c) % 3 === 0, (r, c) => ((r >> 1) + Math.floor(c / 3)) % 2 === 0, (r, c) => (r * c) % 2 + (r * c) % 3 === 0, (r, c) => ((r * c) % 2 + (r * c) % 3) % 2 === 0, (r, c) => ((r + c) % 2 + (r * c) % 3) % 2 === 0]

/** Multiplies in the field of 256 that the check bytes are made in. */
function times(a: number, b: number) { let x = 0; for (let i = 7; i >= 0; i--) { x = (x << 1) ^ ((x >> 7) * 0x11d); x ^= ((b >> i) & 1) * a } return x }
export function checkBytes(data: number[], n: number): number[] {
  // The polynomial whose roots are the first n powers of two, highest first, without its leading 1.
  const by = [...Array<number>(n - 1).fill(0), 1]
  for (let i = 0, root = 1; i < n; i++, root = times(root, 2)) for (let j = 0; j < n; j++) by[j] = times(by[j], root) ^ (by[j + 1] ?? 0)
  const left = Array<number>(n).fill(0)
  for (const d of data) { const f = d ^ left.shift()!; left.push(0); by.forEach((x, i) => { left[i] ^= times(x, f) }) }
  return left
}
/** How hard a code is to read, by the rules of the standard: long runs, blocks, what looks like a corner, too dark or too light. */
function penalty(m: boolean[][]) {
  const n = m.length; let sum = 0, dark = 0
  for (const at of [(r: number, c: number) => m[r][c], (r: number, c: number) => m[c][r]]) for (let r = 0; r < n; r++) {
    let run = 0, row = ''
    for (let c = 0; c < n; c++) { run = c && at(r, c) === at(r, c - 1) ? run + 1 : 1; if (run === 5) sum += 3; else if (run > 5) sum++; row += at(r, c) ? '1' : '0' }
    for (const x of ['10111010000', '00001011101']) for (let i = row.indexOf(x); i >= 0; i = row.indexOf(x, i + 1)) sum += 40
  }
  for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) { if (m[r][c]) dark++; if (r && c && m[r][c] === m[r - 1][c] && m[r][c] === m[r][c - 1] && m[r][c] === m[r - 1][c - 1]) sum += 3 }
  return sum + Math.floor(Math.abs(dark * 20 - n * n * 10) / (n * n)) * 10
}
export function qr(text: string): boolean[][] | null {
  const bytes = [...new TextEncoder().encode(text)], v = DATA.findIndex(d => bytes.length <= d - 2)
  if (v < 0) return null
  // The kind (bytes), how many, they themselves, four zeros, and filling.
  const half = [4, bytes.length >> 4, bytes.length & 15, ...bytes.flatMap(b => [b >> 4, b & 15]), 0], data = Array.from({ length: half.length / 2 }, (_, i) => (half[2 * i] << 4) | half[2 * i + 1])
  for (let i = 0; data.length < DATA[v]; i++) data.push(i % 2 ? 0x11 : 0xec)
  const all = [...data, ...checkBytes(data, CHECK[v])], n = 21 + 4 * v, fixed: (boolean | undefined)[][] = Array.from({ length: n }, () => Array(n).fill(undefined))
  const set = (r: number, c: number, on: boolean) => { if (r >= 0 && c >= 0 && r < n && c < n) fixed[r][c] = on }
  for (let i = 0; i < n; i++) { set(6, i, i % 2 === 0); set(i, 6, i % 2 === 0) }
  for (const [y, x] of [[3, 3], [3, n - 4], [n - 4, 3]]) for (let r = -4; r <= 4; r++) for (let c = -4; c <= 4; c++) { const d = Math.max(Math.abs(r), Math.abs(c)); set(y + r, x + c, d !== 2 && d !== 4) }
  if (v) for (let r = -2; r <= 2; r++) for (let c = -2; c <= 2; c++) set(n - 7 + r, n - 7 + c, Math.max(Math.abs(r), Math.abs(c)) !== 1)
  const format = (mask: number) => {
    let left = (8 | mask) << 10; for (let i = 14; i >= 10; i--) if ((left >> i) & 1) left ^= 0x537 << (i - 10)
    const bits = (((8 | mask) << 10) | left) ^ 0x5412, bit = (i: number) => ((bits >> i) & 1) === 1
    for (let i = 0; i < 6; i++) { set(i, 8, bit(i)); set(8, 5 - i, bit(9 + i)) }
    set(7, 8, bit(6)); set(8, 8, bit(7)); set(8, 7, bit(8))
    for (let i = 0; i < 8; i++) set(8, n - 1 - i, bit(i))
    for (let i = 8; i < 15; i++) set(n - 15 + i, 8, bit(i))
    set(n - 8, 8, true)
  }
  format(0)
  // Two columns at a time from the right, up and down in turns, around what is fixed.
  const order: [number, number][] = []
  for (let right = n - 1, up = true; right > 0; right -= 2, up = !up) { if (right === 6) right = 5; for (let i = 0; i < n; i++) for (const c of [right, right - 1]) { const r = up ? n - 1 - i : i; if (fixed[r][c] === undefined) order.push([r, c]) } }
  let best: boolean[][] | null = null, least = Infinity
  MASKS.forEach((flips, mask) => {
    format(mask)
    const m = fixed.map(row => row.map(x => x === true))
    order.forEach(([r, c], i) => { m[r][c] = (((all[i >> 3] ?? 0) >> (7 - (i & 7))) & 1) === 1 !== flips(r, c) })
    const p = penalty(m); if (p < least) { least = p; best = m }
  })
  return best
}
/** The dark squares as one path, a square being 1 wide. */
export const drawn = (m: boolean[][]) => m.map((row, r) => row.map((on, c) => on && !row[c - 1] ? `M${c} ${r}h${row.slice(c).findIndex(x => !x) < 0 ? row.length - c : row.slice(c).findIndex(x => !x)}v1H${c}z` : '').join('')).join('')
