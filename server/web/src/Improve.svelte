<script lang="ts">
  import { api, type Schemas } from './lib/api'
  /** Making one performer's photo or scene's cover sharper: the button beside Edit, and what follows below the picture. */
  let { one = $bindable(), id, of = 'performer', changed, place }: { one: Schemas['BetterOne'] | null; id: number; of?: 'performer' | 'scene'; changed: () => Promise<unknown>; place: 'button' | 'photo' } = $props()
  const at = $derived(`/better-pictures/${of}/${id}`)
  const it = $derived(of === 'scene' ? 'cover' : 'photo')
  let asked = $state(false), busy = $state(false), wrong = $state('')
  const read = async () => { one = await api.get<Schemas['BetterOne']>(at) }
  // While it is being made: asked again until it is there. One loop, however often an answer comes in.
  const waits = $derived(place === 'photo' && one?.state === 'making')
  $effect(() => {
    if (!waits) return
    let timer = 0, on = true
    const again = async () => { try { await read() } catch { /* it is asked again */ } if (on) timer = window.setTimeout(again, 1500) }
    timer = window.setTimeout(again, 1500)
    return () => { on = false; clearTimeout(timer) }
  })
  async function go(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const make = () => go(async () => { await api.post(`/better-pictures/${of}`, { ids: [id], again: true }); asked = true })
  const answer = (b: { keep?: number[]; leave?: number[] }) => go(async () => { asked = false; await api.post(`/better-pictures/${of}/answer`, b); await changed() })
</script>
{#if place === 'button'}{#if one && ['small', 'fine', 'left', 'failed'].includes(one.state)}<button class="do edit1 imp" disabled={busy} onclick={make}>Improve {it}</button>{/if}
{:else if one}<div class="shunder" aria-live="polite">
  {#if one.state === 'making'}<span class="shbusy" class:still={!!one.waits}>{one.waits ?? one.note ?? 'Making it sharper'}</span><button class="do" disabled={busy} onclick={() => go(() => api.delete(`/better-pictures/${of}?id=${id}`))}>Stop</button>
  {:else if one.state === 'ready'}<button class="do main" disabled={busy} onclick={() => answer({ keep: [id] })}>Keep the sharper one</button><button class="do" disabled={busy} onclick={() => answer({ leave: [id] })}>Discard</button>
  {:else if one.state === 'failed'}<span>It couldn’t be made sharper. The log says why</span>
  {:else if one.state === 'kept'}<button class="do" disabled={busy} onclick={() => go(async () => { await api.post(`${at}/original`, {}); await changed() })}>Back to the original {it}</button>{/if}
  {#if asked && one.state === 'left'}<span>Nothing better to offer: this {it} is as large as it gets</span>{/if}
  {#if wrong}<span role="alert">{wrong}</span>{/if}
</div>{/if}
