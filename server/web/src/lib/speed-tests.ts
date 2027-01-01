import type { Schemas } from './api'
/** For a kind of request that was recorded, one that can be in a suite. Recordings have no ids, so the first thing of its kind in the library takes their place; what was sent isn't known either. */
export function fitting(kind: string): Schemas['SpeedRequest'] | null {
  const [method, path = ''] = kind.split(' ')
  const plugin = method === 'POST' && /^\/plugins\/[^/{]+\/api\/[^/{]+$/.test(path)
  if (method !== 'GET' && !plugin) return null
  const things: Record<string, string> = { scenes: 'scene', performers: 'performer', studios: 'studio', tags: 'tag', moments: 'moment', pictures: 'picture' }
  const filled = path.replace(/^\/(\w+)\/\{(id|hash)\}/, (all, of: string) => things[of] ? `/${of}/{${things[of]}}` : all)
  // Anything else in there has no such stand-in.
  if (/\{(?!scene\}|performer\}|studio\}|tag\}|moment\}|picture\})/.test(filled)) return null
  return { name: '', method: method as 'GET' | 'POST', path: filled + (/\/frame$/.test(filled) ? '?at=5' : /^\/pictures\//.test(filled) ? '?w=480' : ''), ...(plugin ? { body: {} } : {}) }
}
/** −12% faster, +30% slower, that there is no clear difference, or that other work disturbed it. */
export function says(c: Schemas['SpeedChange'] | null | undefined): string {
  if (!c) return ''
  return c.verdict === 'unsure' ? 'can’t tell' : c.verdict === 'same' ? 'about the same' : `${c.verdict === 'faster' ? '−' : '+'}${Math.abs(c.percent).toFixed(Math.abs(c.percent) < 10 ? 1 : 0)}% ${c.verdict}`
}
/** The run to compare with at first: the last one before it of the same suite and kind of build. */
export const before = (run: Schemas['SpeedRunAbout'], all: readonly Schemas['SpeedRunAbout'][]) => all.filter(r => r.suite === run.suite && r.optimized === run.optimized && r.id < run.id).sort((a, b) => b.id - a.id)[0]
