import { expect, test } from 'vitest'
import { checkBytes, drawn, qr } from './qr'
test('the check bytes are those of the example in the standard', () => {
  expect(checkBytes([0x10, 0x20, 0x0c, 0x56, 0x61, 0x80, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11], 10)).toEqual([0xa5, 0x24, 0xd4, 0xc1, 0xed, 0x36, 0xc7, 0x87, 0x2c, 0x55])
})
test('it grows with the text, and gives up on one that is too long', () => {
  expect([17, 18, 32, 53, 78, 106].map(n => qr('a'.repeat(n))!.length)).toEqual([21, 25, 25, 29, 33, 37])
  expect(qr('a'.repeat(107))).toBeNull()
})
/** Read back the way a phone does, apart from finding it in a picture: which mask, then the squares in turns. */
function read(m: boolean[][]) {
  const n = m.length, format = [0, 1, 2, 3, 4, 5].map(i => +m[8][i]).join('').slice(0, 5), mask = parseInt(format, 2) ^ 0b10101
  const flips = [(r: number, c: number) => (r + c) % 2, (r: number) => r % 2, (_: number, c: number) => c % 3, (r: number, c: number) => (r + c) % 3, (r: number, c: number) => ((r >> 1) + Math.floor(c / 3)) % 2, (r: number, c: number) => (r * c) % 2 + (r * c) % 3, (r: number, c: number) => ((r * c) % 2 + (r * c) % 3) % 2, (r: number, c: number) => ((r + c) % 2 + (r * c) % 3) % 2][mask & 7]
  const kept = (r: number, c: number) => r === 6 || c === 6 || (r < 9 && c < 9) || (r < 9 && c >= n - 8) || (r >= n - 8 && c < 9) || (n > 21 && Math.abs(r - n + 7) < 3 && Math.abs(c - n + 7) < 3)
  let bits = ''
  for (let right = n - 1, up = true; right > 0; right -= 2, up = !up) { if (right === 6) right--; for (let i = 0; i < n; i++) for (const c of [right, right - 1]) { const r = up ? n - 1 - i : i; if (!kept(r, c)) bits += +(m[r][c] !== (flips(r, c) === 0)) } }
  const at = (i: number) => parseInt(bits.slice(4 + 8 * i, 12 + 8 * i), 2)
  return { level: mask >> 3, kind: bits.slice(0, 4), text: String.fromCharCode(...Array.from({ length: at(0) }, (_, i) => at(i + 1))) }
}
test('an address comes back out of it, whatever its length', () => {
  for (const a of ['http://a.test', 'http://alcova.test:8600', 'http://[2001:db8::1]:8600', 'https://alcova.a-rather-long-name.example.org:8443', 'https://' + 'x'.repeat(60) + '.example']) expect(read(qr(a)!)).toEqual({ level: 1, kind: '0100', text: a })
})
test('its path covers each dark square once', () => {
  const m = qr('http://alcova.test')!, path = drawn(m)
  expect([...path.matchAll(/M(\d+) \d+h(\d+)v1H\1z/g)].reduce((n, x) => n + +x[2], 0)).toBe(m.flat().filter(Boolean).length)
})
