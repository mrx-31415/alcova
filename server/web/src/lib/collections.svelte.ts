import { api } from './api'
/** What was just done to a collection, with the run that undoes it: shown until the page changes. */
export const store = $state<{ done: { run: number | null; said: string } | null }>({ done: null })
/** The collection someone is going through: the one they opened or stepped in last. A scene can be in many. */
export const going = $state<{ id: number }>({ id: 0 })
export const did = (run: number | null | undefined, said: string) => { store.done = { run: run ?? null, said } }
/** The same, on the page this leads to. */
export function leave(to: string, run: number | null | undefined, said: string) { addEventListener('hashchange', () => did(run, said), { once: true }); location.hash = to }
export async function undo() {
  const run = store.done?.run
  if (!run) return
  await api.post(`/runs/${run}/undo`, {})
  store.done = { run: null, said: 'Put back as it was' }
}
addEventListener('hashchange', () => { store.done = null; if (!/^#\/(scene|collection)\//.test(location.hash)) going.id = 0 })
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
