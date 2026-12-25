<script lang="ts">
  import { untrack } from 'svelte'
  import { type Schemas } from './lib/api'
  import { ask, known, since, saved } from './lib/pages'
  import { app } from './lib/state.svelte'
  import { num } from './lib/format'
  import { fitting } from './lib/studio-filter'
  import { inside } from './lib/inside.svelte'
  import { keep, look } from './lib/studios.svelte'
  import { studioParts } from './lib/picked.svelte'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import StudioTile from './StudioTile.svelte'
  /** Every studio you see scenes of, as cards with their newest stills. */
  let { visible = true, total = $bindable(null) }: { visible?: boolean; total?: number | null } = $props()
  type Card = Schemas['StudioCard']
  // A library can have a thousand studios: they are drawn a few rows at a time, as the list is scrolled.
  let drawn = $state(48), end = $state<HTMLElement>()
  $effect(() => { if (!end) return; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) drawn += 48 }, { rootMargin: '1200px' }); o.observe(end); return () => o.disconnect() })
  let all = $state<Card[] | null>(null), wrong = $state('')
  // Back here a moment later, the list shows at once and is asked again.
  $effect(() => untrack(() => { all ??= known<Card[]>('/studios') ?? null; ask<Card[]>('/studios').then(l => (all = l)).catch(e => (wrong = (e as Error).message)) }))
  // Kept behind the other pages: back in view, it is asked again only if something changed meanwhile.
  const changed = since(() => app.revision)
  $effect(() => { if (!visible) return; untrack(() => { if (changed()) saved().then(() => { ask<Card[]>('/studios').then(l => (all = l)).catch(() => {}) }) }) })
  const there = inside('studios', () => look.scene, () => visible)
  const names = $derived(new Map((all ?? []).map(s => [s.id, s.name])))
  const list = $derived.by(() => {
    const l = fitting(all ?? [], look, app.studio, there.ids)
    return look.sort === 'name' ? [...l].sort((a, b) => a.name.localeCompare(b.name)) : l
  })
  $effect(() => { total = all && !there.waiting ? list.length : null })
  const is = (n: number, one: string) => `${num(n)} ${n === 1 ? one : one + 's'}`
</script>
<div class="head"><h1>Studios {#if all && !there.waiting}<span class="n">{num(list.length)}</span>{/if}</h1>
  <div class="chips"><Chips parts={studioParts()} /></div>
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" value={look.sort} onchange={e => { look.sort = e.currentTarget.value as typeof look.sort; keep() }}><option value="scenes">Most scenes</option><option value="name">Name</option></select></label>
</div>
{#if wrong || there.wrong}<p class="wrong" role="alert">{wrong || there.wrong}</p>{/if}
{#if all && !there.waiting}
  <div class="stl">{#each list.slice(0, drawn) as s (s.id)}<StudioTile {s} line={[s.below && `${is(s.below, 'studio')} below`, s.parent != null && names.get(s.parent) && `in ${names.get(s.parent)}`].filter(Boolean).join(' · ')} />{/each}</div>
  <div class="end" bind:this={end}></div>
  {#if !list.length}<p class="mock">{studioParts().length ? 'No studios fit.' : app.studio.trim() ? 'No studio has that in its name.' : 'No studios yet. They come with scenes whose details are filled in.'}</p>{/if}
{/if}
<style>
  .stl { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 18px; }
  @media (max-width: 760px) { .stl { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; } }
</style>
