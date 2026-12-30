<script module lang="ts">
  // What was typed stays when the panel is drawn again.
  const typed: Record<string, string> = $state({})
  /** What is typed in a list of the panel of scenes, for the server to look for. */
  export const lookedFor = (kind: string) => (typed[kind] ?? '').trim().toLowerCase()
  /** How many of a list are shown: at first, for what is typed above it, and in the search over all filters. */
  export const MOST = { first: 7, typed: 20, found: 6 }
</script>
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { alwaysAny, choose, within, type Chip, type Choice, type Kind } from './lib/filter'
  import type { Schemas } from './lib/api'
  import { num } from './lib/format'
  import { called } from './lib/conditions'
  import { app } from './lib/state.svelte'
  import Fold from './Fold.svelte'
  import Icon from './Icon.svelte'
  type Item = { id: number | string; name: string; count?: number }
  /** A list of things to include or exclude. What is chosen stays at the top. */
  let { kind, name, items, all = false, folds = false, find, more, also = 0, open, empty = false, into, pre = '', cut }: { /** The server sent only these items of a longer list: the rest of its answer, and what it looked for */ cut?: Schemas['FilterList'] & { find: string }; /** Where choices go, if not into the filter of the scenes, and what the keys of its chips start with */ into?: { set: Choice; changed(): void }; pre?: string; kind: Kind; name: string; items: Item[]; /** A short list that is always the same: all of it is shown */ all?: boolean; /** One line until it is opened */ folds?: boolean; /** Only what fits this, from the search over all filters; nothing at all if nothing does */ find?: string; /** What else is in the same part, and how much of it is chosen */ more?: Snippet; also?: number; /** From the search to the part with all of it */ open?: () => void; /** What is chosen leaves nothing to offer */ empty?: boolean } = $props()
  const set = $derived(into?.set ?? app.set), changed = () => (into ? into.changed() : app.changed()), picked = $derived(set.chips.filter(c => c.kind === kind)), text = $derived((find ?? typed[pre + kind] ?? '').trim().toLowerCase())
  const has = (x: Item) => x.name.toLowerCase().includes(text)
  // An answer for other letters than these is looked through until the right one comes, and doesn't say how many there are.
  const late = $derived(!!cut && cut.find.toLowerCase() !== text)
  const rest = $derived(items.filter(x => !picked.some(c => c.id === x.id) && (cut && !late || has(x)))), counts = $derived(new Map([...items, ...(cut?.kept ?? [])].map(x => [x.id, x.count])))
  const shown = $derived(rest.slice(0, all ? undefined : text ? MOST.typed : MOST.first)), beyond = $derived(late ? 0 : (cut?.fits ?? rest.length) - shown.length)
  const pick = (x: Item, not: boolean) => { choose(set, { kind, id: x.id, name: x.name }, not); changed() }
</script>
{#snippet row(x: Item, c?: Chip)}
  <li data-edit={c && `${pre}${kind}:${x.id}`} class:in={c && !c.not} class:out={c?.not}>
    <button class="yes" aria-pressed={!!c && !c.not} title="Include" onclick={() => pick(x, false)}><span class="mark">{#if c && !c.not}<Icon name="check" />{/if}</span><span class="what">{x.name}</span>{#if !c?.not && counts.get(x.id) != null}<i>{num(counts.get(x.id)!)}</i>{/if}</button>
    <button class="no" aria-pressed={!!c?.not} aria-label="Exclude {x.name}" title="Exclude" onclick={() => pick(x, true)}><Icon name="minus" /></button>
  </li>
{/snippet}
{#snippet left(n: number, how: string)}{#if n > 0}<li class="none">{num(n)} more. {how}.</li>{/if}{/snippet}
{#snippet found()}{@const whole = called(name, text)}{@const fit = items.filter(has)}{@const l = cut && !late ? items : whole ? [...fit, ...items.filter(x => !fit.includes(x))] : fit}{@const fits = cut && !late ? cut.fits : fit.length}{@const n = late ? 0 : cut ? (whole ? cut.all : cut.fits) : l.length}
  {#if l.length}<section><h4>{name}</h4><ul>{#each l.slice(0, MOST.found) as x (x.id)}{@render row(x, picked.find(c => c.id === x.id))}{/each}{#if fits > MOST.found || !open}{@render left(n - MOST.found, 'Type more of the name')}{:else if n > MOST.found}<li class="none"><button class="addor" onclick={open}>Open {name} to see {num(n - MOST.found)} more</button></li>{/if}</ul></section>{/if}
{/snippet}
{#snippet list()}
  <!-- In a group any one is enough already, whatever list it is from. -->
  {#if !alwaysAny(kind) && within(set, kind).length > 1 && set.mode !== 'any'}
    <div class="seg small">{#each [[false, 'All of these'], [true, 'Any of these']] as const as [any, t] (t)}<button aria-pressed={!!set.any[kind] === any} onclick={() => { set.any[kind] = any; changed() }}>{t}</button>{/each}</div>
  {/if}
  {#if !all && (cut ? cut.all + cut.kept.length : items.length) > MOST.first || text}<input type="search" placeholder="Find {name.toLowerCase()}" aria-label="Find {name.toLowerCase()}" bind:value={typed[pre + kind]} />{/if}
  <ul>
    {#each picked as c (c.id)}{@render row(c, c)}{/each}
    {#each shown as x (x.id)}{@render row(x)}{/each}
    {#if !all}{@render left(beyond, text ? 'Type more of the name' : 'Type above to find them')}{/if}
    {#if text && !rest.length && !late}<li class="none">Nothing found</li>{:else if empty && !late && !items.length && !picked.length}<li class="none">Nothing among what is shown</li>{/if}
  </ul>
{/snippet}
{#if find != null}{@render found()}{:else}<section>{#if folds}<Fold {name} n={picked.length + also}>{@render list()}{@render more?.()}</Fold>{:else}<h4>{name}</h4>{@render list()}{/if}</section>{/if}
