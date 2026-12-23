<script lang="ts">
  import { untrack } from 'svelte'
  import { type Schemas } from './lib/api'
  import { ask, known, since, saved } from './lib/pages'
  import { app } from './lib/state.svelte'
  import { num } from './lib/format'
  import CollectionEdit from './CollectionEdit.svelte'
  import Did from './Did.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** Every collection you see scenes of, as cards. */
  let { visible = true }: { visible?: boolean } = $props()
  type Card = Schemas['CollectionCard']
  let all = $state<Card[] | null>(null), wrong = $state(''), sort = $state<'name' | 'changed' | 'scenes'>('name'), making = $state(false)
  const read = () => ask<Card[]>('/collections').then(l => { all = l; wrong = '' }).catch(e => { wrong = (e as Error).message })
  $effect(() => untrack(() => { all ??= known<Card[]>('/collections') ?? null; read() }))
  // Kept behind the other pages: back in view, it is asked again only if something changed meanwhile.
  const changed = since(() => app.revision)
  $effect(() => { void app.revision; if (!visible) return; untrack(() => { if (changed()) saved().then(read) }) })
  const list = $derived.by(() => {
    const w = app.collection.trim().toLowerCase(), l = (all ?? []).filter(k => k.name.toLowerCase().includes(w))
    return l.sort((a, b) => (sort === 'changed' ? b.updated_at - a.updated_at : sort === 'scenes' ? b.scenes - a.scenes : 0) || a.name.localeCompare(b.name))
  })
</script>
<div class="head"><h1>Collections {#if all}<span class="n">{num(list.length)}</span>{/if}</h1><div class="chips"></div>
  {#if app.me?.can_edit}<button class="headb" title="New collection" aria-label="New collection" onclick={() => (making = true)}><Icon name="plus" /><span>New</span></button>{/if}
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" bind:value={sort}><option value="name">Name</option><option value="changed">Last changed</option><option value="scenes">Most scenes</option></select></label>
</div>
{#if visible}<Did changed={read} />{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if all}
  <div class="kgrid">{#each list as k (k.id)}<a class="kcard" href="#/collection/{k.id}">
    <span class="kpic" class:many={k.scenes > 1}><span>{#if k.picture}<Picture hash={k.picture} sizes="(max-width:760px) 50vw, 320px" />{:else}<Icon name="collection" />{/if}</span></span>
    <b>{k.name}</b><small>{num(k.scenes)} {k.scenes === 1 ? 'scene' : 'scenes'}</small></a>{/each}</div>
  {#if !all.length}<Empty text="No collections yet. Put scenes that belong together in one, such as a series, in the order you like.">{#if app.me?.can_edit}<button class="do main start" onclick={() => (making = true)}>New collection</button>{/if}</Empty>
  {:else if !list.length}<p class="mock">No collection has that in its name.</p>{/if}
{/if}
{#if making}<CollectionEdit close={() => (making = false)} />{/if}
<style>
  .kgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 22px 18px; }
  .kcard { display: grid; gap: 3px; min-width: 0; }
  .kcard b { margin-top: 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kcard small { color: var(--dim); }
  .kcard:hover b { color: var(--accent); }
  /* Two edges behind the picture: a stack, unlike a single scene. */
  .kpic { position: relative; display: block; padding-top: 10px; }
  .kpic.many::before, .kpic.many::after { content: ''; position: absolute; border-radius: calc(12px * var(--rs)) calc(12px * var(--rs)) 0 0; background: var(--up); height: 20px; }
  .kpic.many::before { top: 0; left: 9%; right: 9%; opacity: .55; }
  .kpic.many::after { top: 5px; left: 4.5%; right: 4.5%; box-shadow: 0 -1px 0 var(--bg); }
  .kpic > span { position: relative; z-index: 1; display: grid; place-items: center; aspect-ratio: 16 / 9; border-radius: calc(14px * var(--rs)); overflow: hidden; background: var(--up); color: var(--dim); }
  .kpic :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .kpic :global(svg) { width: 40px; height: 40px; }
  @media (max-width: 760px) { .kgrid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px 12px; } }
</style>
