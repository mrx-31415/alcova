import { api, type Schemas } from './api'
import { called, KINDS, rows } from './plugins'
import { app } from './state.svelte'
import type { Plugged } from './settings'
let all = $state.raw<Plugged[]>([])
/** The plugins here and their settings, for finding one. */
export const plugged = () => all
/** Asked when someone begins to look for a setting, not with every page. Until it is here, and if it can't be read, the others are found. */
export async function learnPlugins() {
  if (!app.rights.includes('administrator')) return
  try {
    const [here, from] = await Promise.all([api.get<Schemas['Plugin'][]>('/plugins'), api.get<Schemas['PluginSources']>('/plugin-sources').catch(() => null)])
    const more = (from?.sources ?? []).flatMap(s => s.plugins).filter(p => !here.some(h => h.id === p.id))
    all = [...here.map(p => ({
      id: p.id, name: p.name ?? p.id, words: 'uninstall ' + (p.asks?.adds ?? []).map(a => KINDS[a] ?? a).join(' '),
      settings: [...rows(p), ...Object.keys((p.settings ?? {}) as Record<string, unknown>).map(k => ({ id: `${p.id}.${k}`, name: called(k), words: [p.help[k], ...(p.choices?.[k] ?? [])].filter(Boolean).join(' ') }))],
    })), ...more.map(p => ({ id: p.id, name: p.name, words: 'install ' + p.about, settings: [] }))]
  } catch { /* the settings of Alcova itself are still found */ }
}
