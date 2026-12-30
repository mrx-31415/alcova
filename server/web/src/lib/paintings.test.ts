import { expect, it } from 'vitest'
import { PAINTED, file, paintings } from './paintings'
it('has a picture for every layer of every painting, for dark and light pages, and one for the chooser', () => {
  const used = new Set<string>()
  for (const kind of PAINTED) for (const mode of ['dark', 'light'] as const) for (const layer of ['small', ...paintings[kind]().planes.flatMap(p => p.picture ?? [])]) {
    const at = file(kind, layer, mode); expect(at, `${kind} ${layer} ${mode}`).toMatch(/\.webp/); used.add(at)
  }
  // None that nothing shows.
  expect(Object.keys(import.meta.glob('../backdrops/*.webp')).length).toBe(used.size)
})
