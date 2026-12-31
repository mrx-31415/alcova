<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { bothOf, type Pair } from './lib/better'
  /** Making one performer's photo or scene's cover sharper. It starts in the Edit window, and is used as soon as it is made. The page says something while it is made, and shows it when it comes. */
  let { one = $bindable(), pair = $bindable(null), id, of = 'performer', changed, place, began, compare }: { one: Schemas['BetterOne'] | null
    /** The two, to show until the page is left or it is closed: made while one looked, or asked for */ pair?: Pair | null
    id: number; of?: 'performer' | 'scene'; changed: () => Promise<unknown>; place: 'edit' | 'page'; /** It started */ began?: () => void; /** Shows the two on the page */ compare?: () => void } = $props()
  const at = $derived(`/better-pictures/${of}/${id}`)
  const it = $derived(of === 'scene' ? 'cover' : 'photo')
  let made = $state(false), had = '', was = '', el = $state<HTMLElement>(), busy = $state(false), wrong = $state(''), says = $state('')
  const read = async () => { one = await api.get<Schemas['BetterOne']>(at) }
  // While it is being made: asked again until it is there. One loop, however often an answer comes in.
  const waits = $derived(place === 'page' && one?.state === 'making')
  $effect(() => {
    if (!waits) return
    let timer = 0, on = true
    const again = async () => { try { await read() } catch { /* it is asked again */ } if (on) timer = window.setTimeout(again, 1500) }
    timer = window.setTimeout(again, 1500)
    return () => { on = false; clearTimeout(timer) }
  })
  $effect(() => {
    const o = one
    if (place !== 'page' || !o) return
    untrack(() => {
      // On a phone the Edit button is below the picture: back to where it will show.
      if (o.state === 'making' && was && was !== 'making') setTimeout(() => (of === 'performer' ? el?.parentElement : el)?.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' }), 100)
      was = o.state
      if (o.state === 'making') { if (!made) { made = true; had = o.src ?? ''; pair = null; says = '' } return }
      if (!made) { if (pair && o.src) pair = { ...pair, old: o.state === 'ready' }; return }
      made = false
      if (o.src && o.original && o.src !== had) { pair = bothOf(o, true); changed().catch(() => {}) }
      else if (o.failed || o.state === 'failed') says = 'It couldn’t be made sharper. The log says why'
      else if (had) says = 'Made again. It came out the same as before'
      else if (o.state === 'left') says = `Nothing better to offer: this ${it} is as large as it gets`
    })
  })
  async function go(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const make = () => go(async () => { await api.post(`/better-pictures/${of}`, { ids: [id], again: true }); await read(); began?.() })
  const back = () => go(async () => { await api.post(`${at}/original`, {}); await changed() })
  const use = () => go(async () => { await api.post(`/better-pictures/${of}/answer`, { keep: [id] }); await changed() })
</script>
{#snippet other()}{#if one?.state === 'kept'}<button class="do" type="button" disabled={busy} onclick={back}>Back to the original{place === 'edit' ? ` ${it}` : ''}</button>{:else if one?.state === 'ready'}<button class="do" type="button" disabled={busy} onclick={use}>Use the sharper {place === 'edit' ? it : 'one'}</button>{/if}{/snippet}
{#if place === 'edit'}{#if one}
  {#if ['small', 'fine', 'left', 'failed'].includes(one.state)}<button class="do" type="button" disabled={busy} onclick={make}>Improve {it}</button>
  {:else if one.state === 'making'}<small>Being made sharper. It shows on the page when it is ready</small>
  {:else}{#if compare}<button class="do" type="button" onclick={compare}>Compare</button>{/if}{@render other()}{#if one.changed}<button class="do" type="button" disabled={busy} title="The plugin or its settings changed since" onclick={make}>Make it again</button>{/if}{/if}
  {#if one.state === 'failed'}<small>Making it sharper went wrong last time</small>{/if}
  {#if wrong}<small class="wrong" role="alert">{wrong}</small>{/if}{/if}
{:else if one}<div class="shunder" aria-live="polite" bind:this={el}>
  {#if one.state === 'making'}<span class="shbusy" class:still={!!one.waits}>{one.waits ?? one.note ?? 'Making it sharper'}</span><button class="do" disabled={busy} onclick={() => go(async () => { await api.delete(`/better-pictures/${of}?id=${id}`); made = false })}>Stop</button>
  {:else if pair}{@render other()}<button class="do" onclick={() => (pair = null)}>Close</button>
  {:else if says}<span>{says}</span>{/if}
  {#if wrong}<span role="alert">{wrong}</span>{/if}
</div>{/if}
