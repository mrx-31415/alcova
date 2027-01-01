import type { Schemas } from './api'
import { bytes } from './format'
/** A plugin's own name for a setting, as people read it. */
export const called = (k: string) => k[0].toUpperCase() + k.slice(1).replaceAll('_', ' ')
/** One that only describes pages has nothing that runs. */
export const hasProgram = (p: Pick<Schemas['Plugin'], 'asks'>) => !!p.asks?.adds.some(a => a !== 'screens' && a !== 'api')
/** What can be set for a plugin besides its own settings, by what it does. `id` is its row on the page, and never that of a setting. */
export function rows(p: Schemas['Plugin']): { id: string; name: string; words: string }[] {
  const adds = p.asks?.adds ?? [], on = p.state === 'on', row = (id: string, name: string, words: string) => ({ id: `${p.id}..${id}`, name, words })
  return [
    ...(adds.includes('moments') ? [row('new', 'Run on new scenes by itself', 'automatic scan added'), row('keep', 'Moments and tags it finds', 'ask me add what it is sure of everything save results'), row('many', 'Run on many scenes', 'scan select studio collection batch')] : []),
    ...(adds.includes('training') && on ? [row('training', 'Train its model', 'training learn own model improve background pause stop')] : []),
    ...(p.trial && on ? [row('speed', 'What suits this hardware', 'benchmark speed test try measure fast slow performance recommended settings computer')] : []),
    ...(adds.includes('portrait-clip') ? [row('who', 'For which performers', 'list selection'), row('most', 'At most', 'limit number of performers')] : []),
    ...(adds.includes('better-picture') && on ? [row('small', 'Small photos and covers', 'improve sharper upscale larger portraits quality resolution'), row('covers', 'New covers', 'improve sharper automatic by itself added scenes'), row('photos', 'New photos of performers', 'improve sharper automatic by itself added portraits')] : []),
    ...(p.asks && !adds.includes('recommendations') && hasProgram(p) ? [row('where', 'Where it runs', 'here elsewhere either server worker machine computer')] : []),
    ...(adds.includes('moments') && on ? [row('words', 'What its words mean', 'tags labels titles')] : []),
    ...(p.asks && on ? [row('may', 'What it may do', `permissions allowed ${may(p.asks).join(' ')}`)] : []),
  ]
}
/** What plugins may do, in words. */
export const KINDS: Record<string, string> = { training: 'Training of its own model, when nothing else has to be done', 'picture-answers': 'Answers about pictures, for plugins that ask', 'portrait-clip': 'Moving portraits of performers', 'better-picture': 'Sharper versions of photos and covers. The originals are kept', moments: 'A timeline of what is in a video, and moments from it', recommendations: 'Lists of scenes, for each person who asks for them', api: 'Requests it answers itself, for its pages and other programs', screens: 'Pages where you choose and see what fits', pages: 'Pages of its own, for each person who asks for its lists' }
const READS: Record<string, string> = { 'scene.pictures': 'Single pictures of the scenes someone asks about', 'vision.answers': 'What a vision model says about pictures, of the scenes the person who uses it can see', 'performer.photo': "Performers' photos", picture: 'The photos and covers it is asked to make sharper', 'scene.video': 'The video of the scenes it goes through', 'person.library': 'What a person watched, rated and can see, once that person asks for lists', 'visual.frames': 'What frames look like, of the scenes the person who uses it can see', 'scene.groups': 'Which scenes are from the same studios, without their names, of what the person who uses it can see', tags: 'The tags the person who uses it can see, and what is under what', 'tags.examples': 'The pictures that show what a tag means, of what the person who uses it can see' }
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
/** Some settings in words, such as "Model Large, look every 1 second". */
export const inWords = (s: Record<string, unknown>) => Object.entries(s).map(([k, v], i) => `${i ? called(k).toLowerCase() : called(k)} ${v}`).join(', ')
/** How long something takes, about. */
export const takes = (s: number) => s < 180 ? `${Math.max(1, Math.round(s))} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${Math.round(s / 360) / 10} h`
/** Whether a plugin is set like this already. */
export const isSet = (now: Record<string, unknown>, s: Record<string, unknown>) => Object.entries(s).every(([k, v]) => now[k] === v)
/** What was tried as a table, for choices of one or two settings: the one with fewer values across, the other down. None for others. */
export function grid<T extends { settings: unknown }>(options: T[]) {
  const all = options.map(o => o.settings as Record<string, unknown>), keys = Object.keys(all[0] ?? {})
  if (!keys.length || keys.length > 2 || all.some(s => Object.keys(s).length !== keys.length || keys.some(k => !(k in s)))) return null
  const values = (k: string) => [...new Set(all.map(s => String(s[k])))]
  const [across, down] = keys.length < 2 ? [null, keys[0]] : values(keys[0]).length <= values(keys[1]).length ? keys : [keys[1], keys[0]]
  const cols = across ? values(across) : ['']
  return { across, down, cols, rows: values(down).map(name => ({ name, cells: cols.map(c => options[all.findIndex(s => String(s[down]) === name && (!across || String(s[across]) === c))] ?? null) })) }
}
