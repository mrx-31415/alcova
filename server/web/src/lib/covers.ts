/** The covers of made-up films that the guided setup shows, by the name of the picture. */
export const covers: Record<string, string> = Object.fromEntries(Object.entries(import.meta.glob<string>('../covers/*.webp', { eager: true, query: '?url', import: 'default' })).map(([f, url]) => [f.slice(f.lastIndexOf('/') + 1, -5), url]))
