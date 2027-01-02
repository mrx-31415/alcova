<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num, time } from './lib/format'
  import { steady } from './lib/steady'
  import Glimpse from './Glimpse.svelte'
  import Icon from './Icon.svelte'
  /** Where someone's sparks are, in one scene or for one performer: each place with its picture and a few seconds of it. */
  let { scene, performer, cast = [], total = 0, changed = 0, seek }: { scene?: number; performer?: number; cast?: Schemas['Cast'][]; /** All of the scene's, also those without a place */ total?: number; /** Another number: they are read again */ changed?: number; seek?: (t: number) => void } = $props()
  const FEW = 6, PAGE = 60, of = $derived(scene ? 'scene=' + scene : 'performer=' + performer)
  let all = $state.raw<Schemas['SparkPlaces'] | null>(null), wrong = $state(''), busy = $state(false), turn = 0
  async function read(limit: number, offset = 0) {
    const me = ++turn; busy = true; wrong = ''
    try { const r = await api.get<Schemas['SparkPlaces']>(`/me/sparks/places?${of}&limit=${limit}&offset=${offset}`); if (me === turn) all = offset && all ? { total: r.total, items: [...all.items, ...r.items] } : r } catch (e) { if (me === turn) wrong = (e as Error).message }
    if (me === turn) busy = false
  }
  $effect(() => { void of; untrack(() => { all = null }) })
  $effect(() => { void of; void changed; untrack(() => read(scene ? 500 : Math.max(FEW, Math.min(all?.items.length ?? 0, 500)))) })
  const placed = $derived(all?.items.reduce((n, p) => n + p.sparks, 0) ?? 0), rest = $derived(Math.max(0, total - placed))
  const names = (p: Schemas['SparkPlace']) => cast.filter(c => p.performers.includes(c.id)).map(c => c.name).join(', ')
</script>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if all}
  {#if performer && all.total}<div class="head"><h2>Sparks</h2><span class="n">{num(all.total)} {all.total === 1 ? 'place' : 'places'}</span></div>{/if}
  {#if all.items.length}<div class="grid mgrid places" {@attach steady}>{#each all.items as p (p.id)}<article class="card mark1">
    <Glimpse of="/api/v1/me/sparks/{p.id}" at={p.from} href="#/scene/{p.scene.id}/{Math.floor(p.from)}" label="{num(p.sparks)} {p.sparks === 1 ? 'spark' : 'sparks'} at {time(p.seconds)}{scene ? '' : ` in ${p.scene.title}`}" cover={p.scene.cover} soon go={seek && (() => seek(p.from))}><span class="many"><Icon name="bolt" />{num(p.sparks)}</span></Glimpse>
    {#if !scene}<div class="text"><h3><a href="#/scene/{p.scene.id}">{p.scene.title}</a></h3>{#if p.scene.studio}<p class="from"><a href="#/studio/{p.scene.studio.id}">{p.scene.studio.name}</a></p>{/if}</div>
    {:else if names(p)}<div class="text"><p class="who">For {names(p)}</p></div>{/if}
  </article>{/each}</div>{/if}
  {#if performer && all.items.length < all.total}<button class="do more" disabled={busy} onclick={() => read(PAGE, all!.items.length)}>Show more</button>{/if}
  {#if scene && rest}<p class="hint2">{num(rest)} {rest === 1 ? 'spark has' : 'sparks have'} no place in the video, such as those counted in Stash before.</p>{/if}
{/if}
<style>
  .many { position: absolute; z-index: 1; left: 8px; bottom: 8px; display: inline-flex; align-items: center; gap: 3px; padding: 1px 7px 1px 4px; border-radius: calc(7px * var(--rs)); background: #000000b3; color: #fff; font-size: 12.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .many :global(svg) { width: 14px; height: 14px; }
  .places { grid-template-columns: repeat(auto-fill, minmax(min(100%, 220px), 1fr)); }
  .more { margin-top: 12px; }
  @media (max-width: 520px) { .places { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
