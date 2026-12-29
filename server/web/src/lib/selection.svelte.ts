import { api } from './api'
import { num } from './format'
import { between, holds, portions } from './stretch'

export function selection(
  kind: 'scenes' | 'performers',
  items: () => readonly { id: number }[],
  total: () => number | null,
  request: () => { query: string; turn: number } | null,
) {
  const selector = kind === 'scenes' ? '.card[data-id]' : '.person[data-id]'
  const state = $state({ choosing: false, picked: [] as number[], whole: false, some: false, count: 40 as number | null, from: 1 as number | null, taking: false, error: '' })
  let last: number | null = null, of = '', takingTurn = 0

  function back() { takingTurn++; state.taking = false; state.some = false; state.error = '' }
  function stop() { state.choosing = false; state.picked = []; state.whole = false; last = null; back() }
  function add(ids: number[], end: number | null) {
    state.picked = [...new Set([...(state.whole ? [] : state.picked), ...ids])]
    state.whole = false
    last = end
  }
  function reach(id: number) { add(between(items().map(item => item.id), last, id), id) }
  const held = holds(() => state.choosing, card => { navigator.vibrate?.(10); reach(+card.dataset.id!) }, selector)
  function pick(e: MouseEvent) {
    if (!state.choosing) return
    const card = (e.target as HTMLElement).closest<HTMLElement>(selector)
    if (!card) return
    e.preventDefault(); e.stopPropagation()
    const id = +card.dataset.id!
    if (e.shiftKey) return reach(id)
    if (state.whole) { state.whole = false; state.picked = [] }
    last = id
    state.picked = state.picked.includes(id) ? state.picked.filter(i => i !== id) : [...state.picked, id]
  }

  function askSome() {
    const q = request()?.query
    if (q !== undefined && q !== of) { of = q; state.from = 1 }
    state.some = true; state.error = ''
  }
  async function take(e: SubmitEvent) {
    e.preventDefault()
    const q = request(), start = state.from, count = state.count, all = total() ?? 0
    if (state.taking || !count || !start || !q) return
    if (start > all) { state.error = `There are only ${num(all)}`; return }
    const me = ++takingTurn, ids: number[] = []
    const current = () => me === takingTurn && q.turn === request()?.turn
    state.taking = true; state.error = ''
    try {
      for (const p of portions(start, count, all)) {
        const r = await api.post<{ items: { id: number }[] }>(`/${kind}/query`, { ...JSON.parse(q.query), ...p })
        if (!current()) return
        ids.push(...r.items.map(item => item.id))
      }
      add(ids, ids.at(-1) ?? null)
      of = q.query; state.from = start + ids.length; state.some = false
    } catch (e) { if (current()) state.error = (e as Error).message }
    finally { if (me === takingTurn) state.taking = false }
  }

  return { state, get many() { return state.whole ? (total() ?? 0) : state.picked.length }, held, pick, askSome, take, back, stop }
}
