<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  import StudioTile from './StudioTile.svelte'
  /** Every studio you see scenes of, as cards with their newest stills. */
  type Card = Schemas['StudioCard']
  let all = $state<Card[] | null>(null), wrong = $state(''), q = $state(''), sort = $state<'scenes' | 'name'>('scenes'), tops = $state(false)
  $effect(() => untrack(() => { api.get<Card[]>('/studios').then(l => (all = l)).catch(e => (wrong = (e as Error).message)) }))
  const names = $derived(new Map((all ?? []).map(s => [s.id, s.name])))
  const list = $derived.by(() => {
    const w = q.trim().toLowerCase()
    const l = (all ?? []).filter(s => (!tops || s.parent == null) && (!w || s.name.toLowerCase().includes(w)))
    return sort === 'name' ? [...l].sort((a, b) => a.name.localeCompare(b.name)) : l
  })
  const is = (n: number, one: string) => `${num(n)} ${n === 1 ? one : one + 's'}`
</script>
<div class="head"><h1>Studios {#if all}<span class="n">{num(list.length)}</span>{/if}</h1>
  <label class="tick"><input type="checkbox" bind:checked={tops} />Only those at the top</label>
  <label class="sel"><span>Sort</span><Icon name="sort" /><select bind:value={sort}><option value="scenes">Most scenes</option><option value="name">Name</option></select></label>
</div>
<div class="pbar"><input type="search" class="pq" placeholder="Find a studio" aria-label="Find a studio" autocomplete="off" bind:value={q} /></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if all}
  <div class="stl">{#each list as s (s.id)}<StudioTile {s} line={[s.below && `${is(s.below, 'studio')} below`, s.parent != null && names.get(s.parent) && `in ${names.get(s.parent)}`].filter(Boolean).join(' · ')} />{/each}</div>
  {#if !list.length}<p class="mock">{q.trim() ? 'No studio has that in its name.' : 'No studios yet. They come with scenes whose details are filled in.'}</p>{/if}
{/if}
<style>
  .stl { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 18px; }
  @media (max-width: 760px) { .stl { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; } }
</style>
