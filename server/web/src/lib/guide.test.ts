// @ts-expect-error The web app has no Node types; the tests run in Node.
import { readFileSync, readdirSync } from 'node:fs'
import { expect, test } from 'vitest'
const guide = readFileSync('../../docs/guide.md', 'utf8')
test('every name in the user guide is on a screen', () => {
  const app = ['src', 'src/lib'].flatMap(d => (readdirSync(d) as string[]).filter(f => /\.(svelte|ts)$/.test(f) && !f.endsWith('.test.ts')).map(f => readFileSync(`${d}/${f}`, 'utf8'))).join('\n')
  // At the start of a line it is a small heading of the guide itself; one that ends in a colon or a full stop is too.
  const names = [...guide.matchAll(/\*\*([^*]+)\*\*/g)].filter(m => guide[m.index - 1] !== '\n' && !/[.:]$/.test(m[1])).map(m => m[1].replace(/\s+/g, ' '))
  expect(names.length).toBeGreaterThan(60)
  expect([...new Set(names)].filter(n => !app.includes(n))).toEqual([])
})
test('every link in the user guide leads to one of its headings', () => {
  const at = [...guide.matchAll(/^###? (.+)$/gm)].map(m => '#' + m[1].toLowerCase().replaceAll(' ', '-'))
  const to = [...guide.matchAll(/\]\(([^)]+)\)/g)].map(m => m[1]); expect(to.length).toBeGreaterThan(9); expect(to.filter(l => !at.includes(l))).toEqual([])
})
