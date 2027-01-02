<script lang="ts">
  import { word } from './lib/answering'
  import { api, only, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { burst, middle } from './lib/juice'
  import type { Player } from './lib/player'
  import { saving } from './lib/saving.svelte'
  import { spots, together } from './lib/sparks'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  /** A press says one liked this, just now. In a scene it remembers where the video is, and asks who it was for without stopping it. */
  let { scene, performer, cast = [], view = null, length = 0, total = $bindable(), saved = $bindable(0) }: { scene?: number; performer?: number; cast?: Schemas['Cast'][]; view?: Player | null; length?: number; total: number; /** Goes up with each change that arrived */ saved?: number } = $props()
  type One = { key: string; seconds: number | null; id?: number; performer?: number | null; sent: Promise<number> }
  let before = $state.raw<Schemas['Spark'][]>([]), mine = $state.raw<One[]>([]), last = $state.raw<One[]>([]), chosen = $state<number | null>(null), row = $state<HTMLElement>(), inside = $state<HTMLButtonElement>()
  const all = $derived([...before.filter(b => !mine.some(m => m.id === b.id)), ...mine])
  $effect(() => { if (scene) api.get<Schemas['Spark'][]>('/me/sparks?scene=' + scene).then(l => (before = l), () => {}) })
  $effect(() => { view?.sparks(spots(all, length), cast) })
  $effect(() => { view?.key('o', () => give()) })

  let timer: ReturnType<typeof setTimeout>
  $effect(() => () => clearTimeout(timer))
  function close(after: number) {
    clearTimeout(timer)
    // Someone who got there by keys is still choosing.
    timer = setTimeout(() => { if (chosen == null && row?.querySelector(':focus-visible')) return close(after); if (row?.contains(document.activeElement)) inside?.focus({ preventScroll: true }); last = [] }, after)
  }
  // One after another, so that what is pressed last is what stays.
  let line: Promise<unknown> = Promise.resolve()
  const after = (f: () => Promise<unknown>) => (line = line.then(f, f))
  const why = (e: unknown) => (e as Error).message

  function give(from?: Element) {
    if (only.looking) return
    const t = view?.video.currentTime ?? 0, seconds = scene && t > 0 ? Math.round(t * 10) / 10 : null, key = word()
    // It has a name of its own, so it can be sent until it arrives and still counts once.
    const sent = api.post<Schemas['SparkKept']>('/me/sparks', { request: key, ...(scene ? { scene, seconds } : { performer }) }, { retry: true }).then(r => r.id)
    const one: One = { key, seconds, sent }
    last = last.length && chosen == null && together(last.at(-1)!.seconds, seconds) ? [...last, one] : [one]
    chosen = null; mine = [...mine, one]; total++
    sent.then(id => { one.id = id; mine = [...mine]; saved++ }, e => { drop(one); saving.say(`Your spark couldn’t be saved. ${why(e)}`) })
    burst(middle(from ?? inside), 12); close(6000)
  }
  function drop(one: One) { if (!mine.includes(one)) return; mine = mine.filter(m => m !== one); last = last.filter(m => m !== one); total-- }
  function undo() {
    const one = last.at(-1)
    if (!one) return
    drop(one); if (last.length) close(6000)
    void after(async () => {
      let id: number
      try { id = await one.sent } catch { return }
      try { await api.delete('/me/sparks/' + id); saved++ } catch (e) { mine = [...mine, one]; total++; saving.say(`Your spark couldn’t be taken back. ${why(e)}`) }
    })
  }
  function whose(id: number) {
    const of = last, was = chosen, now = was === id ? null : id, says = (p: number | null) => { for (const o of of) o.performer = p; mine = [...mine] }
    chosen = now; says(now); close(now == null ? 6000 : 1500)
    void after(async () => {
      const ids = (await Promise.allSettled(of.map(o => o.sent))).flatMap(r => (r.status === 'fulfilled' ? [r.value] : []))
      try { if (ids.length) { await api.put('/me/sparks/whose', { sparks: ids, performer: now }); saved++ } } catch (e) { says(was); if (last === of) chosen = was; saving.say(`Who it was for couldn’t be saved. ${why(e)}`) }
    })
  }
  const move = (e: HTMLElement, into: HTMLElement) => { into.append(e); return { destroy() { e.remove() } } }
  const title = $derived(performer ? 'Give a spark: you like them' : 'Give a spark: you like this, just now')
</script>
<button class="spark" class:some={total > 0} {title} aria-label="Give a spark, {num(total)} given" onclick={e => give(e.currentTarget)}><Icon name="bolt" /><span>{total ? num(total) : 'Spark'}</span></button>
{#if !scene && last.length}<button class="linkish" onclick={undo}>Undo</button>{/if}
{#if scene && view}
  <div class="spin" use:move={view.box}>
    <button class="go" title="Give a spark (o)" aria-label="Give a spark (o)" bind:this={inside} onclick={e => give(e.currentTarget)}><Icon name="bolt" /></button>
    {#if last.length}<div class="for" role="group" aria-label={cast.length > 1 ? 'Who was it for?' : 'Spark given'} bind:this={row}>
      <button class="un" onclick={undo}>Undo</button>
      {#if cast.length > 1}{#each cast as p (p.id)}<button class="who" title={p.name} aria-label="For {p.name}" aria-pressed={chosen === p.id} onclick={() => whose(p.id)}><Photo name={p.name} hash={p.picture} sizes="44px" /></button>{/each}{/if}
    </div>{/if}
  </div>
{/if}
<style>
  .spark { display: inline-flex; align-items: center; gap: 5px; min-height: 44px; padding: 0 6px; border-radius: calc(12px * var(--rs)); color: var(--dim); font-weight: 600; font-variant-numeric: tabular-nums; }
  .spark:active :global(svg), .go:active :global(svg) { transform: scale(1.25); }
  .spark :global(svg), .go :global(svg) { transition: transform .15s; }
  .some { color: var(--accent3); }
  /* In the player it also shows in full screen. The faces stay while the other controls go. */
  .spin { position: absolute; z-index: 4; right: 16px; bottom: 86px; max-width: calc(100% - 32px); display: flex; flex-direction: row-reverse; align-items: flex-end; gap: 8px; pointer-events: none; color: #fff; }
  .go { flex: none; display: grid; place-items: center; width: 44px; height: 44px; border-radius: calc(22px * var(--rs)); background: #000b; opacity: 0; transition: opacity .2s; }
  :global(.player.show) .go, .go:focus-visible, .go:has(+ .for) { opacity: 1; pointer-events: auto; }
  .for { display: flex; flex-flow: row-reverse wrap-reverse; gap: 6px; pointer-events: auto; animation: in .18s ease-out; }
  .who { width: 44px; height: 44px; padding: 0; border-radius: 50%; overflow: hidden; box-shadow: 0 0 0 2px #fff8; }
  .who :global(.photo) { width: 100%; height: 100%; aspect-ratio: 1; border-radius: 0; }
  .who[aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent3); }
  .un { height: 44px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: #000b; font-weight: 650; }
  :global(.player.jumping) .spin { visibility: hidden; }
  /* Skipping the intro is at the same side. */
  :global(.player:has(.spin) .past) { right: 70px; }
  :global(.player:has(.for) :is(.past, .goon)) { visibility: hidden; }
  @keyframes in { from { opacity: 0; transform: translateX(10px); } }
  @media (prefers-reduced-motion: reduce) { .for { animation: none; } }
</style>
