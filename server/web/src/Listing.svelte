<script lang="ts">
  import type { Snippet } from 'svelte'
  import { api } from './lib/api'
  import { word } from './lib/answering'
  import { num } from './lib/format'
  import { fewest, pair, versioned, wordsOf } from './lib/given'
  import { besides, itemOf, leaves, named, type Item } from './lib/listed'
  import { address, type Block } from './lib/screens'
  import { treeOf } from './lib/tag-tree'
  import { byId, load } from './lib/tags.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  /** What a plugin lists, to look through, and one of it to change. Its requests are described in docs/v1/plugin-screens.md. */
  let { plugin, block, items, to, reload, pick, grow }: { plugin: string; block: Extract<Block, { block: 'list' }>; items?: Item[]; /** The address of this page with one of them chosen, or none */ to: (id: string | null) => string; /** After a change */ reload: () => Promise<unknown>; /** Chooses another, and says which tag it stands for */ pick?: Snippet; /** Adds one to the list */ grow?: Snippet } = $props()
  const from = $derived(block.from), ask = <T,>(name: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${name}`, input)
  let typed = $state(''), by = $state(''), opened = $state<(string | number)[]>([]), away = $state(false), put = $state.raw<Item[]>([]), busy = $state(false), wrong = $state('')
  $effect(() => { if (from.tag) load().catch(() => {}) })
  const all = $derived(named(away ? put : (items ?? []), byId())), words = $derived(wordsOf(items ?? [])), q = $derived(typed.trim().toLowerCase())
  const fits = $derived(all.filter(i => i.name.toLowerCase().includes(q)))
  const rows = $derived(by || away ? (by ? fewest(fits, by) : [...fits].sort((a, b) => a.name.localeCompare(b.name))).map(i => ({ key: i.id, i, depth: 0, kids: 0, open: false, dim: false }))
    : treeOf(leaves(all, byId()), new Set(fits.map(i => i.id)), { narrowed: !!q, open: opened, bycat: false, order: (a, b) => a.name.localeCompare(b.name) }).map(r => ({ ...r, i: r.t!.item })))
  const flip = (id: string) => (opened = opened.includes(id) ? opened.filter(x => x !== id) : [...opened, id])
  /** Those that were put away, which the list leaves out unless it is asked. */
  async function fetchAway() { const r = await ask<Record<string, Record<string, unknown>[]>>(from.ask, { [from.away!.field]: true }); put = r[from.list].map(x => itemOf(x, from)).filter(i => i.away) }
  const raw = $derived((items ?? []).find(i => i.id === block.now) ?? put.find(i => i.id === block.now)), one = $derived(raw && named([raw], byId())[0])
  let looked = $state('')
  $effect(() => { const id = block.now; if (id && items && !raw && looked !== id && from.away) { looked = id; fetchAway().catch(e => (wrong = (e as Error).message)) } })
  /** A change that was sent and not answered is sent the same again. */
  const requests = new Map<string, string>()
  const request = (what: string) => { if (!requests.has(what)) requests.set(what, word()); return requests.get(what)! }
  async function run(f: () => Promise<unknown>) {
    if (busy) return
    busy = true; wrong = ''
    try { await f(); requests.clear(); await reload(); if (from.away && (put.length || away)) await fetchAway() } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }

  let name = $state(''), about = $state(''), into = $state(''), joining = $state(false), would = $state.raw<{ moved: number; disagree: number } | null>(null), did = $state.raw<{ receipt?: string; name: string; id: string } | null>(null)
  // By what the plugin has, so what is being written stays when only the numbers change.
  const had = $derived(JSON.stringify([one?.id, raw?.name, raw?.about]))
  $effect(() => { const [, n, a] = JSON.parse(had); name = n ?? ''; about = a ?? '' })
  $effect(() => { void block.now; joining = false; into = ''; would = null; wrong = '' })
  const renames = $derived(raw?.tag == null), changed = $derived(!!raw && (about !== (raw.about ?? '') || (renames && name.trim() !== raw.name)))
  const save = () => run(() => ask(from.edit!, { ...versioned(from, raw!, request(`edit ${name} ${about}`)), [from.name]: renames ? name.trim() : raw!.name, [from.about!]: about.trim() }))
  const shelve = (on: boolean) => run(() => ask(from.away!.ask, { ...versioned(from, raw!, request(`away ${on}`)), [from.away!.field]: on }))
  const others = $derived(named(items ?? [], byId()).filter(i => i.id !== one?.id).sort((a, b) => a.name.localeCompare(b.name))), target = $derived((items ?? []).find(i => i.id === into))
  async function preview() {
    const t = target; would = null; wrong = ''
    if (!raw || !t) return
    try { const r = await ask<{ moved: number; disagree: number }>(from.join!.preview, pair(from, raw, t)); if (into === t.id) would = r } catch (e) { if (into === t.id) wrong = (e as Error).message }
  }
  const apart = $derived(raw?.apart ?? []), could = $derived(from.apart && one ? besides(one.id, named((items ?? []).filter(i => !apart.includes(i.id)), byId()), byId()) : undefined)
  const keepApart = (all: string[]) => run(() => ask(from.apart!.ask, { ...versioned(from, raw!, request(`apart ${one!.id} ${all}`)), with: all }))
  const nameOf = (id: string) => others.find(o => o.id === id)?.name ?? ''
  const join = () => run(async () => {
    const t = target!, was = one!, r = await ask<{ receipt?: string }>(from.join!.ask, { ...pair(from, raw!, t), request: request(`join ${t.id}`) })
    did = { receipt: r.receipt, name: `${was.name} is part of ${nameOf(t.id)} now.`, id: was.id }; location.hash = to(t.id)
  })
  const part = () => run(async () => { const d = did!; await ask(from.join!.undo!, { request: request(`part ${d.receipt}`), receipt: d.receipt }); did = null; location.hash = to(d.id) })
</script>

{#snippet numbers(i: Item)}{#each words as w (w)}<span class="n" class:none={!i.counts?.[w]}>{num(i.counts?.[w] ?? 0)}</span>{/each}{/snippet}

{#if did}<p class="did1" role="status"><span>{did.name}</span>{#if from.join?.undo && did.receipt}<button class="do" disabled={busy} onclick={part}>Undo</button>{/if}<button class="no" aria-label="Close" onclick={() => (did = null)}><Icon name="close" /></button></p>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if block.now}
  <a class="back1" href={to(null)}><Icon name="back" />All of them</a>
  {#if one && raw}<section class="one1" aria-label={one.name}>
    <h2>{one.name}</h2>
    {#if words.length}<dl>{#each words as w (w)}<div><dt>{w}</dt><dd>{num(one.counts?.[w] ?? 0)}</dd></div>{/each}</dl>{/if}
    {#if one.away}<p class="hint2">This one is put away. What was said of it is kept.</p>{:else}{@render pick?.()}{/if}
    {#if from.edit && !one.away}<form onsubmit={e => { e.preventDefault(); if (changed && !busy) save() }}>
      {#if renames}<label><span>Name</span><input type="text" bind:value={name} required maxlength="100" autocomplete="off" /></label>{/if}
      <label><span>What counts, and what doesn’t</span><textarea rows="4" bind:value={about} maxlength="600"></textarea></label>
      {#if changed}<div class="row1"><button class="do main" disabled={busy || (renames && !name.trim())}>Save</button><button class="do" type="button" disabled={busy} onclick={() => { name = raw!.name; about = raw!.about ?? '' }}>Cancel</button></div>{/if}
    </form>{/if}
    {#if from.apart && !one.away}<div class="apart1" role="group" aria-labelledby="apart1"><h3 id="apart1">Can’t be both</h3><p class="hint2">A yes to {one.name} is then a no to these, and the other way round. What you say about a picture yourself always counts.</p>
      {#if apart.some(nameOf)}<ul>{#each apart.filter(nameOf) as id (id)}<li>{nameOf(id)}<button class="no" aria-label="Take out {nameOf(id)}" disabled={busy} onclick={() => keepApart(apart.filter(x => x !== id))}><Icon name="close" /></button></li>{/each}</ul>{/if}
      {#if could && (could.near.length || could.other.length)}<select aria-label="Add one that can’t be together with {one.name}" value="" disabled={busy} onchange={e => { const id = e.currentTarget.value; e.currentTarget.value = ''; if (id) keepApart([...apart, id]) }}><option value="">Add one…</option>
        {#if could.near.length}<optgroup label="Close to it">{#each could.near as o (o.id)}<option value={o.id}>{o.name}</option>{/each}</optgroup>{/if}{#if could.other.length}<optgroup label="All others">{#each could.other as o (o.id)}<option value={o.id}>{o.name}</option>{/each}</optgroup>{/if}</select>{/if}</div>{/if}
    <div class="row1">{#if block.opens && !one.away}<a class="do main" href={address(plugin, block.opens.screen, { [block.opens.value]: one.id })}>{block.opens.name}</a>{/if}
      {#if from.join && !one.away && others.length}<button class="do" aria-expanded={joining} onclick={() => { joining = !joining; into = ''; would = null }}>Join with another…</button>{/if}
      {#if from.away}<button class="do" disabled={busy} onclick={() => shelve(!one!.away)}>{one.away ? 'Take it back' : 'Put away'}</button>{/if}</div>
    {#if joining}<div class="join1"><label><span>{one.name} becomes part of</span><select bind:value={into} onchange={preview}><option value="">Choose…</option>{#each others as o (o.id)}<option value={o.id}>{o.name}</option>{/each}</select></label>
      {#if would}<p>{num(would.moved)} {would.moved === 1 ? 'answer moves' : 'answers move'} to {nameOf(into)}.{#if would.disagree}{' '}The two disagree on {num(would.disagree)} {would.disagree === 1 ? 'picture' : 'pictures'}: there {nameOf(into)} counts.{/if}</p><button class="do main" disabled={busy} onclick={join}>Join them</button>{/if}</div>{/if}
  </section>{:else if items}<Empty text="This one isn’t there any more." />{/if}
{:else}
  <div class="bar1"><input type="text" bind:value={typed} aria-label="Find in {block.title}" placeholder="Find by name" autocomplete="off" maxlength="100" />
    <label><span class="sr">Order</span><select bind:value={by}><option value="">By name</option>{#each words as w (w)}<option value={w}>Fewest {w}</option>{/each}</select></label>
    {#if !away}{@render grow?.()}{/if}
    {#if from.away}<button class="do" aria-pressed={away} disabled={busy} onclick={() => { away = !away; if (away) fetchAway().catch(e => (wrong = (e as Error).message)) }}>Those put away</button>{/if}</div>
  {#if items}
    <div class="list1" role="region" aria-label={block.title}>
      {#if words.length && rows.length}<div class="ln top1" aria-hidden="true"><span class="nm">{num(fits.length)}</span>{#each words as w (w)}<span class="n">{w}</span>{/each}</div>{/if}
      {#each rows as r (r.key)}<div class="ln" class:dim1={r.dim} style="--d:{r.depth}">
        {#if r.kids}<button class="twist" class:open={r.open} disabled={!!q} aria-expanded={r.open} aria-label="{r.open ? 'Close' : 'Open'} {r.i.name}" onclick={() => flip(r.i.id)}></button>{:else if !by && !away}<span class="twist"></span>{/if}
        <a href={to(r.i.id)} aria-label="{r.i.name}{words.map(w => `, ${r.i.counts?.[w] ?? 0} ${w}`).join('')}"><span class="nm">{r.i.name}</span>{@render numbers(r.i)}</a></div>{/each}
    </div>
    {#if !rows.length}<Empty text={q ? 'Nothing has that name.' : away ? 'Nothing is put away.' : 'Nothing here yet.'} />{/if}
  {/if}
{/if}

<style>
  .bar1, .row1 { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .bar1 { margin-bottom: 12px; } .bar1 input { flex: 1 1 200px; } [aria-pressed=true] { background: var(--accent); color: var(--on); }
  input, select, textarea { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font: inherit; font-size: 16px; font-weight: 500; } textarea { padding: 10px 12px; resize: vertical; line-height: 1.45; } .bar1 .do { min-height: 44px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .list1 { max-width: 860px; } .ln { display: flex; align-items: center; padding-left: calc(var(--d, 0) * 20px); border-radius: calc(10px * var(--rs)); } .ln:hover:not(.top1) { background: var(--bg2); } .dim1 .nm { opacity: .6; }
  .ln a { display: flex; flex: 1; align-items: center; min-width: 0; min-height: 44px; padding: 0 8px 0 4px; border-radius: inherit; } .nm { flex: 1; min-width: 0; overflow-wrap: anywhere; font-weight: 600; } .n { flex: none; width: 62px; text-align: right; font-variant-numeric: tabular-nums; } .none { color: var(--dim); opacity: .6; }
  .top1 { padding: 0 8px 4px 40px; color: var(--dim); font-size: 13.5px; } .top1 .nm { font-weight: 500; } .top1 .n:first-letter { text-transform: uppercase; }
  .twist { margin-right: 4px; }
  .back1 { display: inline-flex; align-items: center; gap: 6px; min-height: 44px; padding-right: 12px; color: var(--dim); font-weight: 600; } .back1 :global(svg) { width: 18px; height: 18px; } .back1:hover { color: var(--ink); }
  .one1 { display: grid; gap: 16px; max-width: 760px; margin-bottom: 28px; } h2 { margin: 0; font-size: 24px; overflow-wrap: anywhere; }
  dl { display: flex; flex-wrap: wrap; gap: 10px 28px; margin: 0; } dt { color: var(--dim); font-size: 13.5px; } dt:first-letter { text-transform: uppercase; } dd { margin: 0; font-size: 22px; font-weight: 650; font-variant-numeric: tabular-nums; }
  form, .join1 { display: grid; gap: 12px; } form label, .join1 label { display: grid; gap: 6px; font-weight: 600; font-size: 15px; } .join1 { justify-items: start; padding: 14px; border-radius: calc(14px * var(--rs)); background: var(--bg2); } .join1 label { width: 100%; }
  .apart1 { display: grid; gap: 8px; } h3 { margin: 0; font-size: 15px; } .apart1 ul { display: flex; flex-wrap: wrap; gap: 8px; margin: 0; padding: 0; list-style: none; } .apart1 li { display: flex; align-items: center; min-height: 44px; padding-left: 14px; border-radius: calc(12px * var(--rs)); background: var(--up); font-weight: 600; }
  a.do { display: inline-flex; align-items: center; } .row1 .do { min-height: 44px; }
  .did1 { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-bottom: 14px; padding: 8px 8px 8px 14px; border-radius: calc(12px * var(--rs)); background: var(--up); } .did1 span { flex: 1; min-width: 160px; }
  @media (max-width: 520px) { .n { width: 46px; } .ln { padding-left: calc(var(--d, 0) * 14px); } .top1 { padding-left: 40px; } }
</style>
