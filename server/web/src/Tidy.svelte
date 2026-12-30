<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ago, num } from './lib/format'
  import { byId, load, store } from './lib/tags.svelte'
  import { demo } from './lib/demo.svelte'
  import { startHelp, tried } from './lib/tour.svelte'
  import Help from './Help.svelte'
  import Icon from './Icon.svelte'
  import TagAct from './TagAct.svelte'
  /** What may need tidying among the tags, each with what can be done about it. */
  let real = $state<Schemas['Tidy'] | null>(null), wrong = $state(''), mine = $state<Record<string, number[]>>({}), many = $state<string[]>([]), names = $state(true), busy = $state(false)
  let asks = $state<{ what: 'merge' | 'move' | 'category' | 'delete'; ids: number[]; to?: Schemas['TheirTag'] | null; keep?: number } | null>(null)
  // Help shows an example in place of what is there.
  const got = $derived(demo.tidy?.got ?? real), sel = $derived(demo.tidy?.sel ?? mine), act = $derived(demo.tidy ? demo.tidy.act : asks), done = $derived(demo.tidy ? (demo.tidy.said ? { run: 0, said: demo.tidy.said } : null) : store.done)
  /** Which tag of a group stays, where someone chose another than the first. */
  let stays = $state<Record<string, number>>({})
  const group = (g: Schemas['Untidy']) => g.tags.toSorted((a, b) => a - b).join()
  const stay = (g: Schemas['Untidy']) => stays[group(g)] ?? g.tags[0]
  const pick = (k: string, l: number[]) => { sel[k] = l }
  const ask = (a: typeof asks) => { if (!demo.tidy) asks = a; else if (!a) demo.tidy.act = null; else if (a.what === 'merge') { demo.tidy.act = { what: 'merge', ids: a.ids, keep: a.keep }; tried() } }
  let timer = 0
  async function read() {
    try { await load(true); real = await api.get<Schemas['Tidy']>('/tags/tidy'); wrong = '' } catch (e) { wrong = (e as Error).message }
    clearTimeout(timer); if (real?.working) timer = window.setTimeout(read, 2000)
  }
  $effect(() => untrack(() => { store.done = null; read(); return () => clearTimeout(timer) }))
  const m = $derived(demo.tidy ? new Map(demo.tidy.tags.map(t => [t.id, t])) : store.all ? byId() : new Map())
  const found = $derived(got?.found ?? [])
  const service = $derived(got?.services[0]?.service ?? 'StashDB')
  const KINDS = $derived<Record<string, [string, string]>>({
    theirs: [`One tag on ${service}`, `${service} has these as one tag. The one that stays is linked to it, and takes its name.`],
    same: ['These look like one tag', 'Names that differ only in case, spaces, marks or a plural.'],
    maybe: ['Maybe the same', 'One is the other with a word such as girl or sex added.'],
    alias: ['An other name is another tag', 'One tag has the name of another as an other name.'],
    link: [`Also on ${service}`, `${service} has a tag of this name or other name. Linking gives it ${service}'s category.`],
    renamed: [`Named otherwise on ${service}`, `Linked, but ${service} calls it something else. Its own name becomes an other name.`],
    unused: ['Not used', 'No scene, moment or performer has them, and nothing is below them.'],
    once: ['Used once', 'Only one scene has them. Often a typing mistake, or too fine a tag.'],
    loop: ['Above themselves', 'These are part of a loop in the tree. Open one and take away a tag above it.'],
    loose: ['Not in the tree', 'Nothing is above or below them. Put them under a tag to find them in the tree.'],
    uncategorized: ['Without a category', 'Give them a category to group them on the Tags page.'],
    also: ['Also on sites without categories', 'Sites such as ThePornDB only get a link, so what is found there lands on these tags. Names and places stay as they are.'],
  })
  const of = (k: string) => found.filter(f => f.kind === k)
  const flip = (k: string, id: number) => { const l = sel[k] ?? []; pick(k, l.includes(id) ? l.filter(i => i !== id) : [...l, id]) }
  const did = async (run: number | null, said: string) => { asks = null; store.done = { run, said }; mine = {}; stays = {}; await read() }
  async function undo() { if (demo.tidy || !store.done?.run) return; await api.post(`/runs/${store.done.run}/undo`, {}); store.done = { run: null, said: 'Put back as it was' }; await read() }
  async function link(rows: Schemas['Untidy'][], rename: boolean) {
    busy = true
    try { const r = await api.post<Schemas['TagsChanged']>('/tags/link', { links: rows.map(x => ({ tag: x.tags[0], endpoint: x.to!.endpoint, id: x.to!.id })), names: rename }); await did(r.run ?? null, `Linked ${num(rows.length)} ${rows.length === 1 ? 'tag' : 'tags'}`) }
    catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function mergeAll(groups: Schemas['Untidy'][]) {
    if (demo.tidy) return tried()
    busy = true
    try {
      const r = await api.post<Schemas['TagsChanged']>('/tags/merge-many', { merges: groups.map(g => ({ into: stay(g), tags: g.tags.filter(i => i !== stay(g)), ...(g.to ? { link: { endpoint: g.to.endpoint, id: g.to.id } } : {}) })) })
      store.all = r.tags; await did(r.run ?? null, `Merged ${num(groups.length)} ${groups.length === 1 ? 'group' : 'groups'}`)
    } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function fetchList() { try { await api.post('/tags/categories', null); await read() } catch (e) { wrong = (e as Error).message } }
  const name = (id: number) => m.get(id)?.name ?? ''
</script>
<div class="head"><a class="back" href="#/tags"><Icon name="back" />Tags</a></div>
<div class="head"><h1>Tidy up</h1><button class="help6" aria-label="Help with tidying tags" title="Help with tidying tags" onclick={() => startHelp('tidy')}>?</button></div>
<p class="hint2">What may be untidy among your tags. Everything done here can be undone, also later under Changes.</p>
{#if got}<p class="svc1">{#if !got.services.length}Add a StashDB key under Settings to compare your tags with StashDB's, and to sort them in its categories.
  {:else if got.working}Reading the tags of {got.services.map(s => s.service).join(' and ')}…
  {:else}{#each got.services as s (s.service)}{#if s.at}Compared with the {num(s.tags)} tags of {s.service}, read {ago(s.at)}. {:else}{s.service}'s tags weren't read yet. {/if}{/each}<button class="lnk" onclick={fetchList}>Read again</button>{/if}</p>{/if}
{#if done}<div class="strip" role="status"><span>{done.said}</span>{#if done.run != null}<a class="do" href="#/changes/{done.run}">See what changed</a><button class="do" onclick={undo}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (store.done = null)}><Icon name="close" /></button></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if got && store.all}
  {#if found.some(f => ['same', 'theirs', 'maybe'].includes(f.kind))}<Help of="tidy" title="Some tags look like the same one" says="Want a quick look at how to make them one?" />{/if}
  {#if !found.length}<p class="mock">Nothing to tidy. Every tag has a place.</p>{/if}
  {#each Object.entries(KINDS) as [k, [title, hint]] (k)}{@const gs = of(k)}{#if gs.length}
    {@const pairs = k === 'same' || k === 'alias' || k === 'theirs' || k === 'maybe'}{@const rows = k === 'link' || k === 'renamed' || k === 'also'}
    <section class="tidy1" aria-label={title}><h2>{title} <span class="n">{num(pairs || rows ? gs.length : gs[0].tags.length)}</span></h2><p class="hint2">{hint}</p>
      {#if pairs}
        {@const on = sel[k] ?? []}
        <div class="tidyrows">{#each many.includes(k) ? gs : gs.slice(0, 30) as g, i (i)}<div class="tidyrow"><input type="checkbox" aria-label="Choose {g.tags.map(name).join(' and ')}" checked={on.includes(i)} onchange={() => flip(k, i)} />{#each g.tags as id, j (id)}{#if j}<span class="or">{k === 'alias' ? 'is also' : '·'}</span>{/if}<span class="stay1" class:on={stay(g) === id}><button aria-pressed={stay(g) === id} title={stay(g) === id ? 'This one stays' : 'Keep this one instead'} onclick={() => (stays[group(g)] = id)}>{#if stay(g) === id}<Icon name="check" />{/if}{name(id)}</button><a href="#/tag/{id}" title="Open this tag" aria-label="Open {name(id)}, {num(m.get(id)?.scenes ?? 0)} scenes">{num(m.get(id)?.scenes ?? 0)}</a></span>{/each}{#if g.to}<span class="or">{g.to.service}: {#if g.to.page}<a class="ext1" href={g.to.page} target="_blank" rel="noreferrer" title={g.to.description ?? undefined}>{g.to.name}</a>{:else}{g.to.name}{/if}</span>{/if}<button class="do" onclick={() => ask({ what: 'merge', ids: g.tags, to: g.to, keep: stay(g) })}>Merge</button></div>{/each}</div>
        {#if gs.length > 30 && !many.includes(k)}<button class="every" onclick={() => (many = [...many, k])}>Show all {num(gs.length)}</button>{/if}
        <div class="row2"><button class="do" onclick={() => pick(k, on.length === gs.length ? [] : gs.map((_, i) => i))}>{on.length === gs.length ? 'Choose none' : 'Choose all'}</button>
          {#if on.length}<button class="do main" disabled={busy} onclick={() => mergeAll(on.map(i => gs[i]))}>Merge {num(on.length)}</button><small class="hint2">Each into the tag that is marked</small>{/if}</div>
      {:else if rows}{@const on = sel[k] ?? []}
        <div class="tidyrows">{#each many.includes(k) ? gs : gs.slice(0, 30) as g (g.tags[0])}<label class="tidyrow tick"><input type="checkbox" checked={on.includes(g.tags[0])} onchange={() => flip(k, g.tags[0])} /><a class="chip1" href="#/tag/{g.tags[0]}">{name(g.tags[0])}<i>{num(m.get(g.tags[0])?.scenes ?? 0)}</i></a><span class="or">→</span>{#if g.to?.page}<a class="theirs1 ext1" href={g.to.page} target="_blank" rel="noreferrer" title={g.to.description ?? undefined}>{g.to.name}</a>{:else}<b class="theirs1">{g.to?.name}</b>{/if}{#if g.to?.category}<span class="or">{g.to.category}</span>{/if}</label>{/each}</div>
        {#if gs.length > 30 && !many.includes(k)}<button class="every" onclick={() => (many = [...many, k])}>Show all {num(gs.length)}</button>{/if}
        <div class="row2"><button class="do" onclick={() => pick(k, on.length === gs.length ? [] : gs.map(g => g.tags[0]))}>{on.length === gs.length ? 'Choose none' : 'Choose all'}</button>
          {#if on.length}{#if k === 'also'}<button class="do main" disabled={busy} onclick={() => link(gs.filter(g => on.includes(g.tags[0])), false)}>Link {num(on.length)}</button>
            {:else if k === 'link'}<label class="tick"><input type="checkbox" bind:checked={names} />Also take {service}'s names</label><button class="do main" disabled={busy} onclick={() => link(gs.filter(g => on.includes(g.tags[0])), names)}>Link {num(on.length)}</button>
            {:else}<button class="do main" disabled={busy} onclick={() => link(gs.filter(g => on.includes(g.tags[0])), true)}>Use {service}'s {on.length === 1 ? 'name' : 'names'}</button>{/if}{/if}</div>
      {:else}{@const ids = gs[0].tags}{@const on = sel[k] ?? []}
        <div class="pchips" role="group" aria-label={title}>{#each many.includes(k) ? ids : ids.slice(0, 60) as id (id)}{#if k === 'loop'}<a class="chip1" href="#/tag/{id}">{name(id)}</a>{:else}<button aria-pressed={on.includes(id)} onclick={() => flip(k, id)}>{name(id)}<i>{num(m.get(id)?.scenes ?? 0)}</i></button>{/if}{/each}
          {#if ids.length > 60 && !many.includes(k)}<button class="every" onclick={() => (many = [...many, k])}>All {num(ids.length)}</button>{/if}</div>
        {#if k !== 'loop'}<div class="row2">
          <button class="do" onclick={() => pick(k, on.length === ids.length ? [] : [...ids])}>{on.length === ids.length ? 'Choose none' : 'Choose all'}</button>
          {#if on.length}<button class="do" onclick={() => ask({ what: 'delete', ids: on })}>Delete {num(on.length)}</button>
            {#if k === 'once' && on.length > 1}<button class="do" onclick={() => ask({ what: 'merge', ids: on })}>Merge</button>{/if}
            {#if k !== 'uncategorized'}<button class="do" onclick={() => ask({ what: 'move', ids: on })}>Put under…</button>{/if}
            <button class="do" onclick={() => ask({ what: 'category', ids: on })}>Category…</button>{/if}
        </div>{/if}
      {/if}
    </section>{/if}{/each}
{/if}
{#if act}<TagAct what={act.what} ids={act.ids} to={act.to} keep={act.keep} close={() => ask(null)} done={did} />{/if}
<style>
  /* The tag's name says which one stays, and its number opens it. */
  .stay1 { display: flex; align-items: stretch; min-width: 0; max-width: 100%; min-height: 34px; border-radius: calc(8px * var(--rs)); background: var(--up); font-size: 14px; }
  .stay1 button { display: flex; align-items: center; gap: 5px; min-width: 0; padding: 0 4px 0 11px; overflow-wrap: anywhere; text-align: left; }
  .stay1 button :global(svg) { flex: none; width: 15px; height: 15px; stroke-width: 3; }
  .stay1 a { display: grid; place-items: center; min-width: 32px; padding: 0 9px 0 5px; color: var(--dim); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .stay1 a:hover { text-decoration: underline; }
  .stay1.on { background: var(--accent); color: var(--on); font-weight: 650; text-shadow: none; }
  .stay1.on a { color: inherit; }
  @media (pointer: coarse) { .stay1 { min-height: 42px; } .stay1 a { min-width: 42px; } }
</style>
