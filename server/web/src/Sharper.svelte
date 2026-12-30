<script lang="ts">
  import { onDestroy } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { api, picture, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Compare from './Compare.svelte'
  import Tabs from './Tabs.svelte'
  /** Photos and covers made sharper: many at once, and all that were made, to compare and to put back. New ones come in while one looks. */
  type Of = 'performer' | 'scene'
  type Shown = Schemas['BetterPicture'] & { /** The sharper one as it is loaded here: small, where it is among the pictures */ img: string }
  const KINDS: [Of, 'performers' | 'scenes', string, string][] = [['performer', 'performers', 'photo', 'photos'], ['scene', 'scenes', 'cover', 'covers']], PAGE = 60
  let all = $state<Schemas['BetterOverview'] | null>(null), of = $state<Of>('performer'), list = $state<{ total: number; items: Shown[] } | null>(null), wrong = $state(''), busy = $state(false)
  // Those that came while this page was open wipe in, each once.
  const fresh = new SvelteSet<string>(), going = new SvelteSet<number>()
  const shown = (i: Schemas['BetterPicture']): Shown => ({ ...i, img: i.used ? picture(i.src.split('/').pop()!, wide) : i.src }), wide = $derived(of === 'scene' ? 960 : 480)
  const words = $derived(KINDS.find(k => k[0] === of)!), many = (n: number, k = words) => `${num(n)} ${n === 1 ? k[2] : k[3]}`
  let timer = 0, gone = false, first = true
  onDestroy(() => { gone = true; clearTimeout(timer) })
  async function read() {
    clearTimeout(timer)
    try {
      const was = all, now = await api.get<Schemas['BetterOverview']>('/better-pictures')
      if (first) { first = false; if (!now.performers.made && !now.performers.making && (now.scenes.made || now.scenes.making)) of = 'scene' }
      all = now; wrong = ''
      const k = KINDS.find(k => k[0] === of)![1]
      if (!list || was?.[k].made !== now[k].made || was[k].making !== now[k].making) await fill()
    } catch (e) { wrong = (e as Error).message }
    // Sizes are looked at some at a time, and what is being made comes in while one waits.
    if (!gone && all && (all.unknown || all.performers.making || all.scenes.making)) timer = window.setTimeout(read, all.unknown ? 300 : 2000)
  }
  read()
  async function fill() {
    const k = of, had = list && new Map(list.items.map(i => [i.id, i.src])), l = await api.get<Schemas['BetterList']>(`/better-pictures/${k}?limit=${Math.min(200, Math.max(PAGE, list?.items.length ?? 0))}`)
    if (k !== of) return
    // On what was read further down nothing new comes.
    if (had) for (const i of l.items.slice(0, 200)) { if (had.get(i.id) !== i.src && !more1.has(i.src)) fresh.add(i.src) }
    list = { total: l.total, items: l.items.map(shown) }
  }
  const more1 = new Set<string>()
  const turn = (k: string) => { of = k as Of; list = null; fresh.clear(); more1.clear(); go(fill) }
  const more = () => go(async () => { const k = of, l = await api.get<Schemas['BetterList']>(`/better-pictures/${k}?limit=${PAGE}&offset=${list!.items.length}`); if (k !== of || !list) return; const has = new Set(list.items.map(i => i.id)); for (const i of l.items) more1.add(i.src); list = { total: l.total, items: [...list.items, ...l.items.filter(i => !has.has(i.id)).map(shown)] } })
  async function go(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const make = () => go(async () => { await api.post(`/better-pictures/${of}`, {}); await read() })
  const stop = () => go(async () => { await api.delete(`/better-pictures/${of}`); await read() })
  async function flip(i: Schemas['BetterPicture']) {
    if (going.has(i.id)) return
    going.add(i.id); wrong = ''
    try { await (i.used ? api.post(`/better-pictures/${of}/${i.id}/original`, {}) : api.post(`/better-pictures/${of}/answer`, { keep: [i.id] })); i.used = !i.used } catch (e) { wrong = (e as Error).message } finally { going.delete(i.id) }
  }
</script>
<div class="head"><h1>Sharper pictures</h1></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if all && !all.by && !all.performers.made && !all.scenes.made}<p class="scope">A plugin that makes pictures sharper has to be on first. <a href="#/settings/plugins">Plugins</a></p>
{:else if all}{@const n = all[words[1]]}
  <Tabs tabs={KINDS.map(k => ({ key: k[0], name: k[3][0].toUpperCase() + k[3].slice(1), n: all![k[1]].made || undefined }))} at={of} go={turn} label="Photos or covers" />
  <div role="tabpanel" id="part-{of}" aria-labelledby="tab-{of}">
  {#if all.by && (n.making || n.small || all.unknown)}<div class="lines shmake">
    {#if n.making}<div><span><b>Making {many(n.making)} sharper</b><small>{all.waits ?? 'They come in below, and it goes on when you leave this page'}</small></span><button class="do" disabled={busy} onclick={stop}>Stop</button></div>{/if}
    {#if n.small || all.unknown}<div><span><b>{n.small ? `${num(n.small)} small ${n.small === 1 ? words[2] : words[3]}` : `No small ${words[3]}`}</b><small>{all.unknown ? `Still looking at sizes, ${num(all.unknown)} to go` : 'Smaller than 700 pixels. The originals are kept'}</small></span>{#if n.small}<button class="do" disabled={busy} onclick={make}>Improve {n.small === 1 ? 'it' : 'them'}</button>{/if}</div>{/if}
  </div>{/if}
  {#if list?.items.length}
    <p class="scope shhint"><span class="bymouse">Move over a picture to compare it with the original.</span><span class="bytouch">Tap a picture to see the original.</span></p>
    <div class="shrev" class:covers={of === 'scene'}>{#each list.items as i (i.src)}{@const name = i.name ?? 'Without a title'}
      <article><Compare small fresh={fresh.has(i.src)} old={!i.used} before={picture(i.picture, wide)} after={i.img} alt={name} /><a href="#/{of}/{i.id}">{name}</a><button disabled={going.has(i.id)} aria-label="{i.used ? 'Back to the original' : 'Use the sharper one'}: {name}" onclick={() => flip(i)}>{i.used ? 'Back to the original' : 'Use the sharper one'}</button></article>
    {/each}</div>
    {#if list.total > list.items.length}<button class="do more" disabled={busy} onclick={more}>Show more</button>{/if}
  {:else if list && !n.making}<p class="scope">Nothing made sharper yet. Choose Improve above, select some in the list of {of === 'scene' ? 'scenes' : 'performers'}, or open the Edit window of one.</p>{/if}
  </div>
{/if}
