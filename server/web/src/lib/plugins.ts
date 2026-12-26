import type { Schemas } from './api'
import { bytes } from './format'
/** A plugin's own name for a setting, as people read it. */
export const called = (k: string) => k[0].toUpperCase() + k.slice(1).replaceAll('_', ' ')
/** What plugins may do, in words. */
export const KINDS: Record<string, string> = { 'portrait-clip': 'Moving portraits of performers', moments: 'A timeline of what is in a video, and moments from it', recommendations: 'Lists of scenes, for each person who asks for them', pages: 'Pages of its own, for each person who asks for its lists' }
const READS: Record<string, string> = { 'performer.photo': "Performers' photos", 'scene.video': 'The video of the scenes it goes through', 'person.library': 'What a person watched, rated and can see, once that person asks for lists' }
export function may(p: Schemas['Permissions']) {
  return [...p.adds.map(a => `Adds ${(KINDS[a] ?? a).toLowerCase()}`), ...p.reads.map(r => `Reads ${(READS[r] ?? r).toLowerCase()}`), ...(p.store ? [`Keeps up to ${bytes(p.store)} of its own`] : []),
    ...(p.sites.length ? [`Reaches ${p.sites.join(', ')}`] : ['Reaches no other sites']), ...(p.gpu ? ['Uses the graphics card'] : [])]
}
/** What `asks` wants beyond what was granted. A line may only say it differently, such as reaching nobody any more. */
export function more(asks?: Schemas['Permissions'] | null, granted?: Schemas['Permissions'] | null) {
  if (!asks || !granted) return []
  const extra = { ...asks, adds: asks.adds.filter(a => !granted.adds.includes(a)), reads: asks.reads.filter(r => !granted.reads.includes(r)), sites: asks.sites.filter(s => !granted.sites.includes(s)), gpu: asks.gpu && !granted.gpu, store: (asks.store ?? 0) > (granted.store ?? 0) ? asks.store : null }
  return may(extra).filter(l => l !== 'Reaches no other sites')
}
/** A list is read again by itself after a day, when someone opens the page. */
export const old = (s: { read_at?: number | null }, now = Date.now() / 1000) => !s.read_at || now - s.read_at > 86400
/** The offer of the source that has something newer for a plugin. */
export const update = (all: Schemas['PluginSources'] | null, id: string) => {
  for (const s of all?.sources ?? []) { const p = s.plugins.find(p => p.id === id && p.offer === 'update'); if (p) return { ...p, source: s.address, from: s.name ?? s.address } }
  return null
}
