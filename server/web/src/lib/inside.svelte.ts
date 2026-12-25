import { untrack } from 'svelte'
import { api, type Schemas } from './api'
import { filled, node, type Choice } from './filter'
import { edits } from './pages'
import { app } from './state.svelte'
/** Which studios or tags the scenes that fit have, asked again when what is chosen or the library changes. */
export function inside(kind: 'studios' | 'tags', choice: () => Choice, visible: () => boolean) {
  const on = $derived(filled(choice()))
  // What is shown stays until the answer is here. Only a page that starts with something chosen has nothing to show yet.
  let ids = $state.raw<Set<number> | null>(null), waiting = $state(untrack(() => on)), wrong = $state(''), asked = '', turn = 0
  $effect(() => {
    if (!visible()) return
    if (!on) { turn++; asked = ''; ids = null; waiting = false; wrong = ''; return }
    const filter = node(choice()), key = JSON.stringify([app.revision, edits(), filter])
    if (key === asked) return
    asked = key; const me = ++turn
    api.post<Schemas['Facets']>('/scenes/facets', { filter, limit: 10_000 }).then(f => { if (me === turn) { ids = new Set(f[kind].map(x => x.id)); waiting = false; wrong = '' } })
      .catch(e => { if (me === turn) { asked = ''; wrong = (e as Error).message } })
  })
  return { /** Null lets everything through */ get ids() { return ids }, get waiting() { return waiting }, get wrong() { return wrong } }
}
