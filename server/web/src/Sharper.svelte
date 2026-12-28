<script lang="ts">
  import { onDestroy } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Compare from './Compare.svelte'
  import Icon from './Icon.svelte'
  /** Small photos and covers made sharper, many at once: made first, then looked through. Nothing changes before Keep. */
  type Of = 'performer' | 'scene'
  const KINDS: [Of, 'performers' | 'scenes', string, string][] = [['performer', 'performers', 'photo', 'photos'], ['scene', 'scenes', 'cover', 'covers']]
  let all = $state<Schemas['BetterOverview'] | null>(null), of = $state<Of | null>(null), list = $state<Schemas['BetterList'] | null>(null), wrong = $state(''), busy = $state(false), done = $state<{ run: number; said: string } | null>(null)
  const out = new SvelteSet<number>()
  const words = $derived(KINDS.find(k => k[0] === of) ?? KINDS[0]), many = (n: number, k = words) => `${num(n)} ${n === 1 ? k[2] : k[3]}`
  let timer = 0, gone = false
  onDestroy(() => { gone = true; clearTimeout(timer) })
  async function read() {
    clearTimeout(timer)
    try { all = await api.get<Schemas['BetterOverview']>('/better-pictures'); wrong = '' } catch (e) { wrong = (e as Error).message }
    // Sizes are looked at some at a time, and what is being made comes in while one waits.
    if (!gone && all && (all.unknown || all.performers.making || all.scenes.making)) timer = window.setTimeout(read, all.unknown ? 300 : 3000)
  }
  read()
  async function go(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const make = (k: Of) => go(async () => { done = null; await api.post(`/better-pictures/${k}`, {}); await read() })
  const stop = (k: Of) => go(async () => { await api.delete(`/better-pictures/${k}`); await read() })
  const look = (k: Of) => go(async () => { done = null; out.clear(); list = await api.get<Schemas['BetterList']>(`/better-pictures/${k}`); of = k })
  const answer = (keep: number[], leave: number[]) => go(async () => {
    const k = of!, r = await api.post<Schemas['BetterDone']>(`/better-pictures/${k}/answer`, { keep, leave })
    done = r.run ? { run: r.run, said: `${many(r.kept)} kept` } : null
    out.clear(); list = await api.get<Schemas['BetterList']>(`/better-pictures/${k}`)
    if (!list.items.length) { of = null; list = null }
    scrollTo(0, 0); await read()
  })
  const undo = () => go(async () => { await api.post(`/runs/${done!.run}/undo`, {}); done = null; if (of) list = await api.get<Schemas['BetterList']>(`/better-pictures/${of}`); await read() })
  const flip = (id: number) => { if (!out.delete(id)) out.add(id) }
  const ids = $derived((list?.items ?? []).map(i => i.id))
</script>
<div class="head">{#if of}<button class="back" onclick={() => { of = null; list = null }}><Icon name="back" />Back</button>{/if}<h1>Sharper pictures</h1></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if done}<p class="strip" role="status"><span>{done.said}</span><button class="do" disabled={busy} onclick={undo}>Undo</button></p>{/if}
{#if of && list}
  {#if list.total > list.items.length}<p class="scope">The first {num(list.items.length)} of {num(list.total)}. The rest comes after these.</p>{/if}
  <div class="shrev" class:covers={of === 'scene'}>{#each list.items as i (i.id)}{@const name = i.name ?? 'Without a title'}
    <article class:off={out.has(i.id)}><Compare small before={`/api/v1/pictures/${i.picture}`} after={i.src} alt={name} /><b>{name}</b><button aria-pressed={out.has(i.id)} aria-label="Leave out {name}" onclick={() => flip(i.id)}>{out.has(i.id) ? 'Use it after all' : 'Leave out'}</button></article>
  {/each}</div>
  <div class="shbar"><span>{out.size ? `${num(out.size)} left as ${out.size === 1 ? 'it is' : 'they are'}` : 'Touch a picture to see the old one'}</span>
    <button class="do" disabled={busy} onclick={() => answer([], ids)}>Discard all</button><button class="do main" disabled={busy} onclick={() => answer(ids.filter(i => !out.has(i)), [...out])}>Keep {num(ids.length - out.size)}</button></div>
{:else if all && !all.by}<p class="scope">A plugin that makes pictures sharper has to be on first. <a href="#/settings/plugins">Plugins</a></p>
{:else if all}
  <p class="scope">Made larger and sharper by {all.by}. You look through them before anything changes, and the originals are kept.</p>
  <div class="sets">{#each KINDS as k (k[0])}{@const n = all[k[1]]}<div class="lines">
    {#if n.ready}<div><span><b>{many(n.ready, k)} to look through</b><small>Keep the good ones, leave out the rest</small></span><button class="do main" disabled={busy} onclick={() => look(k[0])}>Look through</button></div>{/if}
    {#if n.making}<div><span><b>Making {many(n.making, k)} sharper</b><small>{all.waits ?? 'It goes on when you leave this page'}</small></span><button class="do" disabled={busy} onclick={() => stop(k[0])}>Stop</button></div>{/if}
    {#if n.small || !(n.ready || n.making)}<div><span><b>{n.small ? `${num(n.small)} small ${n.small === 1 ? k[2] : k[3]}` : `No small ${k[3]}`}</b><small>{all.unknown ? `Still looking at sizes, ${num(all.unknown)} to go` : 'Smaller than 700 pixels'}</small></span>{#if n.small}<button class="do" disabled={busy} onclick={() => make(k[0])}>Improve {n.small === 1 ? 'it' : 'them'}</button>{/if}</div>{/if}
  </div>{/each}</div>
{/if}
