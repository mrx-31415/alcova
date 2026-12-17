import { api, type Card } from './api'
export type Tone = 'neutral' | 'accent' | 'good' | 'bad'
export type Badge = { text: string; tone: Tone }
type Base = { key: string; label: string; help: string }
export type Field = Base & ({ type: 'text'; default: string } | { type: 'number'; default: number; min: number; max: number; step: number } | { type: 'toggle'; default: boolean } | { type: 'choice'; default: string; options: string[] })
export type Values = Record<string, string | number | boolean>
export type Plugin = { id: string; enabled: boolean; running: boolean; trouble: string | null; restarts: number; settings: Values
  manifest: { name: string; description: string; badges: boolean; covers: boolean; actions: { id: string; label: string }[]; settings: Field[] } }
export type Answer = { message: string; tone: Tone; form: Field[] }

class Plugins {
  list = $state.raw<Plugin[]>([])
  covers = $state<string | null>(null)
  badges = $state.raw(new Map<number, Record<string, Badge[]>>())
  #wait = new Map<number, Record<string, Badge[]>>()
  #frame = 0
  load = () => api<{ plugins: Plugin[]; covers: string | null }>('/plugins').then(r => {
    const on = (l: Plugin[]) => JSON.stringify(l.filter(p => p.enabled).map(p => [p.id, p.settings]))
    if (on(r.plugins) !== on(this.list)) this.badges = new Map()
    this.list = r.plugins; this.covers = r.covers
  }, () => {})
  get wanted() { return this.list.some(p => p.enabled && p.manifest.badges) }
  ask(cards: Card[]) {
    if (!this.wanted || !cards.length) return
    api<Record<number, Record<string, Badge[]>>>('/badges', cards.map(c => c.id)).then(r => this.add(r), () => {})
  }
  /** However many answers come in, the page is updated at most once per frame. */
  add(r: Record<string, Record<string, Badge[]>>) {
    for (const [id, b] of Object.entries(r)) this.#wait.set(+id, { ...this.#wait.get(+id), ...b })
    this.#frame ||= requestAnimationFrame(() => {
      this.#frame = 0
      const m = new Map(this.badges)
      for (const [id, b] of this.#wait) { const all = { ...m.get(id), ...b }; m.delete(id); m.set(id, all) }
      for (const k of m.keys()) { if (m.size <= 5000) break; m.delete(k) }
      this.#wait.clear(); this.badges = m
    })
  }
  /** In a fixed order, whoever answers first, and never more than fits on a card. */
  of(id: number) { const b = this.badges.get(id); return b ? Object.keys(b).sort().flatMap(k => b[k]).slice(0, 4) : [] }
}
export const plugins = new Plugins()
export const defaults = (f: Field[]): Values => Object.fromEntries(f.map(x => [x.key, x.default]))
