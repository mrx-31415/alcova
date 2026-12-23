<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ask, known, saved, since } from './lib/pages'
  import { app } from './lib/state.svelte'
  import Empty from './Empty.svelte'
  import SceneCard from './SceneCard.svelte'
  /** Scenes one hasn't watched, best first, each with why it is here. */
  type Pick = Schemas['Suggestion']
  type Suggestions = Schemas['Suggestions']
  const PART = 40, at = (n: number) => `/me/for-you?offset=${n}&limit=${PART}`
  let items = $state.raw<Pick[] | null>(null), total = $state(0), wrong = $state(''), busy = false, end = $state<HTMLElement>()
  /** Reads a part, or from the top. The order can change between two parts, by a rating given on another device: then all that was shown is read again. */
  async function read(n: number) {
    busy = true
    try {
      let p = await ask<Suggestions>(at(n)), all = p.items
      if (n && p.revision === order) all = [...(items ?? []), ...p.items]
      else if (n) { all = []; for (let o = 0; o <= n; o += PART) { p = await api.get<Suggestions>(at(o)); all.push(...p.items) } }
      const had = new Set<number>()
      items = all.filter(x => !had.has(x.scene.id) && had.add(x.scene.id)); total = p.total; order = p.revision; next = n + PART; wrong = ''; busy = false
      // On a large screen one part may not reach the bottom.
      tick().then(more)
    } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  const more = () => { if (!busy && next < total && end && end.getBoundingClientRect().top < innerHeight + 900) read(next) }
  let order = 0
  let next = 0
  untrack(() => { const k = known<Suggestions>(at(0)); if (k) { items = k.items; total = k.total; order = k.revision } read(0) })
  // A rating or a favourite given elsewhere changes the order: it is read again, from the top.
  const changed = since(() => app.revision)
  $effect(() => { void app.revision; untrack(() => { if (changed()) saved().then(() => read(0)) }) })
  $effect(() => { if (!end) return; const o = new IntersectionObserver(more, { rootMargin: '900px' }); o.observe(end); return () => o.disconnect() })
  const PAGES: Record<string, string> = { performer: 'performer', studio: 'studio', tag: 'tag' }
  const kind = (r: Schemas['SuggestionReason']) => PAGES[r.why.split('_')[1]]
  const word = (r: Schemas['SuggestionReason']) => (r.why.startsWith('favorite') ? 'Favourite' : 'Rated high')
</script>
<div class="head"><h1>For you</h1></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if items}
  {#if items.length}<p class="hint2">Scenes you haven't watched, by your favourites and ratings. Only you see this list.</p>
    <div class="grid">{#each items as p (p.scene.id)}<div class="pick"><SceneCard scene={p.scene} />
      <p class="why1">{#if p.reasons.length}{#each p.reasons as r, i (r.why + r.item.id)}{#if i}, {/if}<span title={word(r)}>{word(r) === 'Favourite' ? '♥' : '★'}</span> <a href="#/{kind(r)}/{r.item.id}" aria-label="{word(r)}: {r.item.name}">{r.item.name}</a>{/each}{:else}New to you{/if}</p></div>{/each}</div>
    <div bind:this={end}></div>
  {:else}<Empty text="You have watched everything here. New scenes show up as they are added." />{/if}
{/if}
<style>
  .hint2 { margin-bottom: 14px; }
  .pick { min-width: 0; }
  .why1 { margin-top: 4px; overflow: hidden; color: var(--dim); font-size: 13px; text-overflow: ellipsis; white-space: nowrap; }
  .why1 a { color: inherit; } .why1 a:hover { color: var(--accent); }
</style>
