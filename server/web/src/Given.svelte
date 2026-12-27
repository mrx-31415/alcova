<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from './lib/api'
  import { groupsOf, picture, spoken, word, type Says } from './lib/answering'
  import { num, time } from './lib/format'
  import { after, changing, idOf, joined, shows, type Rating } from './lib/given'
  import type { Item } from './lib/listed'
  import type { Block } from './lib/screens'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  /** What someone answered before about one thing, as pictures by answer. Each can be looked at and changed, or many at once. */
  let { plugin, block, item, tag, sort, changed }: { plugin: string; block: Extract<Block, { block: 'answers' }>; /** The thing it is about, for its numbers */ item?: Item; /** The tag it stands for, which can keep a picture as an example */ tag?: { id: number; name: string }; sort: (name: string) => void; /** After a change */ changed: () => void } = $props()
  const ask = <T,>(name: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${name}`, input)
  const key = $derived(block.with[block.key]), order = $derived(block.order)
  let says = $state(untrack(() => block.says[0])), all = $state.raw<Rating[] | null>(null), next = $state<string | null>(null), wrong = $state(''), busy = $state(false), loading = $state(false), turn = 0
  let names = $state.raw(new Map<string, string>()), at = $state<string | null>(null), many = $state(false), picked = $state.raw<string[]>([]), broken = $state.raw<string[]>([]), kept = $state.raw<string[]>([])
  /** What each became, for those that were changed while they are still in sight. */
  let turned = $state.raw(new Map<string, string>()), last = $state.raw<{ receipt: string; before: Rating }[]>([])
  const nameOf = (id: string) => names.get(id) ?? (id === key ? (item?.name ?? id) : id)
  $effect(() => { const w = block.with; untrack(() => ask<{ groups: { name: string; choices: Record<string, unknown>[] }[] }>(block.ask.choices, w).then(r => (names = new Map(groupsOf(r.groups, block.key).flatMap(g => g.choices.map(c => [c.id, c.name])))), () => { /* The pictures are there without the names. */ })) })
  /** What there was stays until the answer is here. */
  async function read(from?: string) {
    const mine = from == null ? ++turn : turn
    if (from != null && loading) return
    loading = true
    try {
      const r = await ask<Record<string, unknown>>(block.ask.list, { ...block.with, says, count: 24, ...(order ? { order: order.order } : {}), ...(from == null ? {} : { after: from }) })
      if (mine !== turn) return
      const got = r[block.at] as Rating[]
      if (from == null) { all = got; turned = new Map(); picked = []; at = null } else all = joined(all ?? [], got)
      next = (r.more as string | null | undefined) ?? null; wrong = ''
    } catch (e) { if (mine === turn) { wrong = (e as Error).message; if (from != null) next = null } } finally { if (mine === turn) loading = false }
  }
  const about = $derived(JSON.stringify([says, order?.order ?? null]))
  $effect(() => { void about; untrack(() => read()) })
  const ending = (from: string) => (el: HTMLElement) => { const w = new IntersectionObserver(es => { if (es.some(e => e.isIntersecting)) read(from) }, { rootMargin: '900px' }); w.observe(el); return () => w.disconnect() }
  const put = (r: Rating, now?: string) => { const id = idOf(r); all = (all ?? []).map(x => (idOf(x) === id ? r : x)); const t = new Map(turned); if (now && now !== says) t.set(id, now); else t.delete(id); turned = t }
  /** The same change to one or many, one after another. What went well stays when a later one doesn't. */
  async function change(those: Rating[], what: Says, clear: string[] = []) {
    if (busy) return
    busy = true; wrong = ''
    const did: typeof last = []
    try {
      for (const r of those) {
        const got = await ask<{ receipt?: string; rating?: { says?: Says; revision?: number } }>(block.ask.save, changing(block.with, r, what, clear, word())), now = after(r, what, clear, got.rating)
        if (got.receipt) did.push({ receipt: got.receipt, before: r })
        // Only what was said of this thing moves it to another list.
        const own = what[key] ?? (clear.includes(key) ? 'gone' : turned.get(idOf(r)))
        put(now, own); picked = picked.filter(p => p !== idOf(r))
      }
    } catch (e) { wrong = those.length > 1 ? `${num(did.length)} of ${num(those.length)} changed. ${(e as Error).message}` : `Not changed: ${(e as Error).message}` } finally { busy = false; if (did.length) { last = did; changed() } }
  }
  async function undo() {
    if (busy) return
    busy = true; wrong = ''
    try { while (last.length) { const l = last[last.length - 1], r = await ask<{ rating?: { says?: Says; revision?: number } }>(block.ask.undo!, { request: word(), receipt: l.receipt }); put({ ...l.before, ...(r.rating ?? {}) }); last = last.slice(0, -1) } }
    catch (e) { wrong = (e as Error).message } finally { busy = false; changed() }
  }
  const chosen = $derived((all ?? []).filter(r => picked.includes(idOf(r)))), i = $derived((all ?? []).findIndex(r => idOf(r) === at)), one = $derived(all?.[i])
  const flip = (id: string) => (picked = picked.includes(id) ? picked.filter(p => p !== id) : [...picked, id])
  const became = (r: Rating) => { const t = turned.get(idOf(r)); return t === 'gone' ? 'Taken away' : t ? `Now ${t}` : '' }
  let box = $state<HTMLDialogElement>()
  $effect(() => { if (one) box?.showModal() })
  // The next one comes while there are still some to look at.
  $effect(() => { if (one && all && next != null && i > all.length - 4) untrack(() => read(next!)) })
  let keeping = $state('')
  async function keep(r: Rating) {
    if (!tag || busy) return
    busy = true; keeping = ''
    try { await api.post(`/tags/${tag.id}/examples`, { scene: r.scene, seconds: r.at, shows: (turned.get(idOf(r)) ?? says) === 'yes', note: null }); kept = [...kept, idOf(r)] } catch (e) { keeping = (e as Error).message } finally { busy = false }
  }
  const clearing = $derived(chosen.filter(r => key in r.says))
</script>

<section class="given" aria-label="What was answered">
  <div class="gtop"><div class="seg" role="group" aria-label="Answers">{#each block.says as w (w)}<button type="button" aria-pressed={says === w} onclick={() => { says = w; last = [] }}>{spoken(w)}{#if item?.counts?.[w] != null}{' '}<small>{num(item.counts[w])}</small>{/if}</button>{/each}</div>
    {#if order}<label><span class="sr">Order</span><select value={order.now} onchange={e => sort(e.currentTarget.value)}>{#each order.of as o (o)}<option>{o}</option>{/each}</select></label>{/if}
    {#if all?.length}<button class="do" aria-pressed={many} onclick={() => { many = !many; picked = [] }}>{many ? 'Done' : 'Choose several'}</button>{/if}
    {#if last.length && block.ask.undo}<button class="do" disabled={busy} onclick={undo}>Undo{#if last.length > 1}{' '}{num(last.length)}{/if}</button>{/if}</div>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if all}
    <ul class="shots2" aria-busy={loading && next == null}>{#each all as r, n (idOf(r))}{@const id = idOf(r)}<li><button class="shot2" class:done1={turned.has(id)} aria-pressed={many ? picked.includes(id) : undefined} aria-label="Picture {n + 1}{shows(r, nameOf) ? `: ${shows(r, nameOf)}` : ''}{became(r) ? `. ${became(r)}` : ''}" onclick={() => { if (many) flip(id); else { keeping = ''; at = id } }}>
        <span class="pic1">{#if broken.includes(id)}<em>No picture</em>{:else}<img src="/api/v1/scenes/{r.scene}/frame?at={r.at}&exact=true" alt="" loading="lazy" onerror={() => (broken = [...broken, id])} />{/if}{#if became(r)}<b>{became(r)}</b>{/if}{#if many && picked.includes(id)}<i><Icon name="check" /></i>{/if}</span>
        <span class="cap">{shows(r, nameOf)}</span></button></li>{/each}</ul>
    {#if !all.length}<Empty text="No picture has this answer yet." />{/if}
    {#if next != null}{#key next}<div class="end" {@attach ending(next)}></div>{/key}{/if}
  {/if}
</section>

{#if many && picked.length}<div class="many1" role="group" aria-label="What was chosen"><b>{num(picked.length)}</b>{#each block.says.filter(w => w !== says) as w (w)}<button class="do" disabled={busy} onclick={() => change(chosen, { [key]: w })}>{spoken(w)}</button>{/each}<button class="do" disabled={busy || clearing.length < chosen.length} title={clearing.length < chosen.length ? 'Some have this answer from another one' : undefined} onclick={() => change(clearing, {}, [key])}>Take away</button></div>{/if}

{#if one}{@const own = one.says[key]}{@const seen = turned.get(idOf(one)) ?? says}<dialog id="edit" class="shown1" bind:this={box} onkeydown={e => e.stopPropagation()} oncancel={e => { e.preventDefault(); at = null }} aria-label="Answer {i + 1}">
  <div class="ehead"><h2>{item?.name ?? 'Answer'}</h2><button class="ex" aria-label="Close" onclick={() => (at = null)}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="big1">{#key idOf(one)}<img src={picture(one)} alt="The scene at {time(one.at)}" />{/key}</div>
    <div class="row2"><button class="do" disabled={i <= 0} onclick={() => (at = idOf(all![i - 1]))}>Previous</button><a class="len1" href="#/scene/{one.scene}/{Math.floor(one.at)}">Open at {time(one.at)}</a><button class="do" disabled={i >= all!.length - 1} onclick={() => (at = idOf(all![i + 1]))}>Next</button></div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    <div class="seg" role="group" aria-label="Is it {item?.name ?? 'this'}?">{#each block.says as w (w)}<button type="button" aria-pressed={seen === w} disabled={busy} onclick={() => { if (own !== w) change([one!], { [key]: w }) }}>{spoken(w)}</button>{/each}</div>
    {#if own == null && seen === 'yes'}<p class="hint2">This comes from what else you said of the picture.</p>{/if}
    {#if Object.keys(one.says).length}<h3>All you said of it</h3><ul class="said1">{#each Object.entries(one.says) as [k, v] (k)}<li><span><b>{nameOf(k)}</b> {spoken(v).toLowerCase()}</span><button class="no" disabled={busy} aria-label="Take away {nameOf(k)}" title="Take away" onclick={() => change([one!], {}, [k])}><Icon name="close" /></button></li>{/each}</ul>{/if}
    {#if keeping}<p class="wrong" role="alert">{keeping}</p>{/if}
    <div class="row2">{#if tag && (seen === 'yes' || seen === 'no')}{#if kept.includes(idOf(one))}<span role="status">Kept as an example of {tag.name}</span>{:else}<button class="do" disabled={busy} onclick={() => keep(one!)}>{seen === 'yes' ? `Keep as an example of ${tag.name}` : `Keep as what isn’t ${tag.name}`}</button>{/if}{/if}{#if last.length && block.ask.undo}<button class="do" disabled={busy} onclick={undo}>Undo</button>{/if}</div>
  </div>
</dialog>{/if}

<style>
  .gtop, .row2 { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; margin-bottom: 12px; } .gtop select { min-height: 44px; max-width: 100%; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; } .do { min-height: 44px; } .do[aria-pressed=true] { background: var(--accent); color: var(--on); }
  .seg { display: flex; flex-wrap: wrap; } .seg button { min-width: 76px; min-height: 44px; padding: 0 14px; white-space: nowrap; } .seg small { font-variant-numeric: tabular-nums; opacity: .8; } .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .shots2 { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(190px, 44%), 1fr)); gap: 12px 10px; margin: 0; padding: 0; list-style: none; } .shot2 { display: block; width: 100%; padding: 0; text-align: left; border-radius: calc(12px * var(--rs)); }
  .pic1 { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; border-radius: calc(12px * var(--rs)); background: var(--up); } .pic1 img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } .pic1 em { color: var(--dim); font-size: 14px; } .pic1 b { position: absolute; left: 8px; bottom: 8px; padding: 3px 9px; border-radius: 8px; background: #000c; color: #fff; font-size: 13.5px; }
  .pic1 i { position: absolute; right: 8px; top: 8px; display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; background: var(--accent); color: var(--on); } .pic1 i :global(svg) { width: 18px; height: 18px; } .done1 img { opacity: .35; } .shot2[aria-pressed=true] .pic1 { box-shadow: 0 0 0 3px var(--accent); }
  .cap { display: -webkit-box; overflow: hidden; margin-top: 4px; color: var(--dim); font-size: 13.5px; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .many1 { position: sticky; z-index: 14; bottom: 12px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; width: fit-content; max-width: 100%; margin: 16px auto 0; padding: 8px 8px 8px 16px; border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line), 0 10px 40px #0008; }
  .big1 { display: grid; place-items: center; min-height: 160px; margin-bottom: 12px; overflow: hidden; border-radius: calc(12px * var(--rs)); background: #000; } .big1 img { display: block; max-width: 100%; max-height: 46dvh; } .len1 { flex: 1; color: var(--dim); text-align: center; } .row2 { justify-content: space-between; margin: 12px 0; }
  @media (max-width: 760px) { .many1 { bottom: calc(84px + env(safe-area-inset-bottom)); } }
  h3 { margin: 16px 0 6px; color: var(--dim); font-size: 14px; font-weight: 600; } .said1 { display: grid; gap: 2px; margin: 0; padding: 0; list-style: none; } .said1 li { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 44px; } .said1 span { min-width: 0; overflow-wrap: anywhere; } .do:disabled { opacity: .45; }
</style>
