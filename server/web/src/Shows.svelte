<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { parts, type Chip } from './lib/filter'
  import { num } from './lib/format'
  import { filterOf, says, simple, toView } from './lib/mood'
  import { moods, type Draft } from './lib/moods.svelte'
  import MoodList from './MoodList.svelte'
  /** What a mood shows, or what is in a profile: two lists, or anything the filters can say. */
  let { d, filter = $bindable(), empty = 'Choose something for Only or Never' }: { d: Draft; /** Null while nothing is chosen */ filter: unknown; empty?: string } = $props()
  const lists = $derived(simple(d.view)), asks = $derived(says(d.view) ? filterOf(d.view) : null)
  $effect(() => { filter = asks })
  const put = (only: Chip[], never: Chip[]) => { d.view = toView({ only, never }) }
  let turn = 0, count = $state<number | null>(null), wrong = $state('')
  $effect(() => {
    const body = asks && JSON.stringify({ filter: asks, guesses: d.guesses }), me = ++turn
    if (!body) { count = null; wrong = ''; return }
    const t = setTimeout(async () => { try { const n = (await api.post<Schemas['MoodCount']>('/me/moods/count', JSON.parse(body))).scenes; if (me === turn) { count = n; wrong = '' } } catch (e) { if (me === turn) { count = null; wrong = (e as Error).message } } }, 120)
    return () => clearTimeout(t)
  })
</script>
{#if lists}{@const taken = [...lists.only, ...lists.never]}
  <MoodList label="Only" says="Shows only scenes with any of these. Leave it empty for no limit." chips={lists.only} not={false} {taken} change={l => put(l, lists.never)} />
  <MoodList label="Never" says="Leaves out every scene with any of these, wherever in it they are." chips={lists.never} not={true} {taken} change={l => put(lists.only, l)} />
{:else}
  <div class="set1 tall"><div><h3>What it shows</h3><p>This says more than Only and Never can show.</p></div>
    <div class="says">{#each d.view.sets.filter(s => parts(s).length) as s, i (i)}{#if i}<b>or</b>{/if}<ul>{#each parts(s) as p (p.key)}<li class="word">{p.not ? 'Not ' : ''}{p.text}</li>{/each}</ul>{/each}</div></div>
{/if}
<div class="set1"><div><h3>More ways to choose</h3><p>Length, date, ratings, groups of all, any and not: everything the filters have.</p></div><button class="do" type="button" onclick={() => moods.open(d)}>Open the filters</button></div>
<div class="set1"><div><h3>Be careful with guesses</h3><p>Also leaves out a scene when a plugin found something in it that is left out here, and nobody answered yet.</p></div><button class="flip" type="button" role="switch" aria-checked={d.guesses} aria-label="Be careful with guesses" onclick={() => (d.guesses = !d.guesses)}><i></i></button></div>
<p class="left" role="status">{#if !asks}{empty}{:else if count != null}Leaves {num(count)} {count === 1 ? 'scene' : 'scenes'}{/if}</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}

<style>
  .left { min-height: 24px; margin: 16px 2px 12px; font-weight: 600; }
  .says { display: grid; gap: 6px; } .says ul { margin: 0; padding-left: 20px; } .says li { overflow-wrap: anywhere; } .says b { color: var(--dim); }
</style>
