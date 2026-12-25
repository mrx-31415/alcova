<script module lang="ts">
  import type { Schemas } from './lib/api'
  type List = 'performers' | 'studio' | 'tags'
  type Named = { id: number; name: string }
  // The last answer, so that coming back shows it at once.
  let last: { key: string; got: Record<List, Named[]> } | undefined
</script>
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { api } from './lib/api'
  import { alwaysAny, node, parts, type Choice, type RangeKey } from './lib/filter'
  import { isOpen } from './lib/folds.svelte'
  import { edits } from './lib/pages'
  import { app } from './lib/state.svelte'
  import Chooser from './Chooser.svelte'
  import Fold from './Fold.svelte'
  import WithPerformer from './WithPerformer.svelte'
  /** Performers, studios and tags by their scenes: one scene has to fit all that is chosen here. */
  let { set, changed, lists, text = '', hits = $bindable(0), also = 0, children }: { set: Choice; changed(): void; lists: List[]; /** Only what fits this, from the search over all filters */ text?: string; /** How much of it does */ hits?: number
    /** What else is in this part, and how much of that is chosen */ children?: Snippet; also?: number } = $props()
  const NAME = 'Their scenes', NAMES: Record<List, string> = { performers: 'Performers', studio: 'Studios', tags: 'Tags of the scene' }
  const into = { get set() { return set }, changed: () => changed() }
  let there = $state.raw<Record<List, Named[]>>(last?.got ?? { performers: [], studio: [], tags: [] }), asked = last?.key ?? '', round = 0
  // Counted only once it is looked at. What is chosen narrows what else there is, as among scenes. How many scenes each has
  // isn't shown: the other numbers here are of what is listed.
  $effect(() => {
    if (!text && !isOpen(NAME)) return
    const ask = lists.map(k => JSON.stringify({ filter: node(set, alwaysAny(k) || set.any[k] ? k : undefined), limit: 5000 })), key = JSON.stringify([app.revision, edits(), lists, ask])
    if (key === asked) return
    asked = key; const me = ++round, made = new Map(ask.map(q => [q, api.post<Schemas['Facets']>('/scenes/facets', JSON.parse(q))]))
    Promise.all(ask.map(q => made.get(q)!)).then(l => {
      if (me !== round) return
      const got: Record<List, Named[]> = { performers: [], studio: [], tags: [] }
      lists.forEach((k, i) => { got[k] = l[i][k === 'studio' ? 'studios' : k].map(({ id, name }) => ({ id, name })) })
      there = got; last = { key, got }
    }).catch(() => { if (me === round) asked = '' })
  })
  type Control = { key: string; name: string; as: string } & ({ span: [RangeKey, min: number, max: number] } | { quality: true } | { tick: 'unplayed' | 'fav' })
  const CONTROLS: Control[] = [
    { key: 'in.year', name: 'Year of the scene', as: 'released date', span: ['year', 1950, 2100] }, { key: 'in.min', name: 'Length, min', as: 'duration', span: ['min', 0, 999] }, { key: 'in.height', name: 'Quality', as: 'resolution 4k 1080p 720p', quality: true },
    { key: 'in.stars', name: 'My rating of the scene', as: 'stars score', span: ['stars', 0, 10] }, { key: 'in.unplayed', name: 'Not watched yet', as: 'seen played', tick: 'unplayed' }, { key: 'in.fav', name: 'Favourite scenes', as: 'favorite heart', tick: 'fav' }]
  const said = (...l: string[]) => l.some(x => x.toLowerCase().includes(text))
  const fit = $derived(CONTROLS.filter(c => !text || said(NAME, c.name, c.as))), named = $derived(lists.filter(k => said(NAMES[k]) || there[k].some(x => said(x.name))))
  $effect(() => { hits = fit.length + named.length })
  const put = (k: RangeKey, i: 0 | 1, v: string) => { const r: [string, string] = [...(set.r[k] ?? ['', ''])]; r[i] = v; set.r[k] = r; changed() }
</script>
{#snippet control(c: Control)}
  <section>{#if !('tick' in c)}<h4>{c.name}</h4>{/if}
    {#if 'span' in c}{@const [k, min, max] = c.span}
      <div class="two" data-edit={c.key}>{#each ['From', 'To'] as l, i (l)}<input type="number" {min} {max} step="1" inputmode="numeric" placeholder={l} aria-label="{c.name} {l.toLowerCase()}" value={set.r[k]?.[i] ?? ''} onchange={e => put(k, i as 0 | 1, e.currentTarget.value)} />{/each}</div>
    {:else if 'quality' in c}
      <div class="seg" role="group" aria-label="Quality" data-edit={c.key}>{#each [[0, 'Any'], [720, '720p'], [1080, '1080p'], [2000, '4K']] as const as [h, t] (h)}<button aria-pressed={set.height === h} onclick={() => { set.height = h; changed() }}>{t}</button>{/each}</div>
    {:else}<label class="tick" data-edit={c.key}><input type="checkbox" checked={set[c.tick]} onchange={e => { set[c.tick] = e.currentTarget.checked; changed() }} />{c.name}</label>{/if}
  </section>
{/snippet}
{#if text}
  {#each named as k (k)}<Chooser kind={k} name={NAMES[k]} items={there[k]} find={text} {into} pre="in." />{/each}
  {#each fit as c (c.key)}{@render control(c)}{/each}
{:else}
  <section><Fold name={NAME} n={parts(set).length + also}>
    {@render children?.()}
    <p class="hint2">At least one of their scenes fits all of this:</p>
    {#each lists as k (k)}<Chooser kind={k} name={NAMES[k]} folds items={there[k]} {into} pre="in." />{/each}
    {#if lists.includes('performers')}<section><WithPerformer {into} pre="in." /></section>{/if}
    {#each CONTROLS as c (c.key)}{@render control(c)}{/each}
  </Fold></section>
{/if}
