<script lang="ts">
  import Empty from './Empty.svelte'
  import { since, saved } from './lib/pages'
  import { untrack } from 'svelte'
  import { api } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { inside } from './lib/inside.svelte'
  import { byId, chosen, descending, GROUPS, keep, load, look, order, reverse, said, SORTS, store } from './lib/tags.svelte'
  import type { Schemas } from './lib/api'
  type Tag = Schemas['TagCard']
  import Chips from './Chips.svelte'
  import { tagParts } from './lib/picked.svelte'
  import Icon from './Icon.svelte'
  import TagAct from './TagAct.svelte'
  /** Every tag: in groups by category, or as the tree they make. */
  let { total = $bindable(null), visible = true }: { total?: number | null; visible?: boolean } = $props()
  let wrong = $state(''), choosing = $state(false), sel = $state<number[]>([]), act = $state<'merge' | 'move' | 'category' | 'delete' | null>(null), all12 = $state<string[]>([])
  $effect(() => untrack(() => { load(true).catch(e => (wrong = (e as Error).message)) }))
  const there = inside('tags', () => look.scene, () => visible), ready = $derived(!!store.all && !there.waiting)
  const list = $derived(ready ? chosen(there.ids).sort(order) : [])
  $effect(() => { total = ready ? list.length : null })
  $effect(() => { if (!visible) choosing = false })
  $effect(() => { document.documentElement.toggleAttribute('data-choosing', choosing); return () => document.documentElement.removeAttribute('data-choosing') })
  // Kept behind the other pages: back in view, it is asked again only if something changed meanwhile.
  const changed = since(() => app.revision)
  $effect(() => { if (!visible) return; untrack(() => { if (changed()) saved().then(() => { load(true).catch(e => (wrong = (e as Error).message)) }) }) })

  // Groups: by category, the biggest first, without one last.
  const groups = $derived.by(() => { const g = new Map<string, typeof list>(); for (const t of list) { const k = t.category ?? 'Other'; g.set(k, [...(g.get(k) ?? []), t]) } return [...g].sort((a, b) => Number(a[0] === 'Other') - Number(b[0] === 'Other') || b[1].length - a[1].length) })
  // The tree: from the top down, under StashDB's groups and categories when there are any. With words or choices, those
  // that fit and what is above them, all open. A tag with two parents is in both places: rows are keyed by their path.
  type Row = { key: string; depth: number; open: boolean; kids: number; dim: boolean; t?: Tag; head?: { id: string; name: string; n: number } }
  const tree = $derived.by(() => {
    const m = byId(), fit = new Set(list.map(t => t.id)), keepIds = new Set(fit)
    const narrowed = !!look.q.trim() || tagParts().length > 0
    if (narrowed) for (const t of list) { const todo = [...t.parents]; while (todo.length) { const p = todo.pop()!; if (!keepIds.has(p)) { keepIds.add(p); todo.push(...(m.get(p)?.parents ?? [])) } } }
    const shown = [...keepIds].map(i => m.get(i)!).filter(Boolean)
    const rows: Row[] = []
    const isOpen = (k: number | string, kids: number) => kids > 0 && (narrowed || look.open.includes(k))
    const add = (t: Tag, depth: number, path: string, been: Set<number>) => {
      const kids = t.children.filter(c => keepIds.has(c) && !been.has(c)).map(c => m.get(c)!).filter(Boolean).sort(order)
      const key = path + '/' + t.id, open = isOpen(t.id, kids.length)
      rows.push({ key, t, depth, open, kids: kids.length, dim: !fit.has(t.id) })
      if (open) for (const k of kids) add(k, depth + 1, key, new Set([...been, k.id]))
    }
    // Tops of a set: those with nothing above them in it; tags only in a loop count as tops themselves.
    const topsOf = (set: Tag[]) => {
      const ids = new Set(set.map(t => t.id)), tops = set.filter(t => !t.parents.some(p => ids.has(p)))
      const reach = new Set<number>(), walk = (i: number) => { if (reach.has(i)) return; reach.add(i); for (const c of m.get(i)?.children ?? []) if (ids.has(c)) walk(c) }
      tops.forEach(t => walk(t.id))
      for (const t of set) if (!reach.has(t.id)) { tops.push(t); walk(t.id) }
      // Branches first, then the tags on their own.
      return tops.sort((a, b) => Number(!a.children.length) - Number(!b.children.length) || order(a, b))
    }
    const head = (id: string, name: string, items: Tag[], depth: number, path: string, inside: () => void) => {
      const key = path + '/' + id, open = isOpen(id, items.length)
      rows.push({ key, depth, open, kids: items.length, dim: false, head: { id, name, n: items.filter(t => fit.has(t.id)).length } })
      if (open) inside()
    }
    if (!look.bycat || !shown.some(t => t.category)) { for (const t of topsOf(shown)) add(t, 0, '', new Set([t.id])); return rows }
    const groups = new Map<string, Map<string, Tag[]>>()
    for (const t of shown) { const g = t.category ? t.group ?? 'own' : 'none', c = t.category ?? ''; if (!groups.has(g)) groups.set(g, new Map()); const cs = groups.get(g)!; cs.set(c, [...(cs.get(c) ?? []), t]) }
    const gorder = [...Object.keys(GROUPS), ...[...groups.keys()].filter(g => !(g in GROUPS) && g !== 'own' && g !== 'none').sort(), 'own', 'none']
    for (const g of gorder.filter(g => groups.has(g))) {
      const cs = groups.get(g)!
      if (g === 'none') { head('g:none', 'No category', cs.get('')!, 0, '', () => { for (const t of topsOf(cs.get('')!)) add(t, 1, '/g:none', new Set([t.id])) }); continue }
      const all = [...cs.values()].flat()
      head('g:' + g, GROUPS[g] ?? (g === 'own' ? 'Your own categories' : g), all, 0, '', () => {
        for (const [c, l] of [...cs].sort((a, b) => a[0].localeCompare(b[0]))) head('c:' + c, c, l, 1, '/g:' + g, () => { for (const t of topsOf(l)) add(t, 2, `/g:${g}/c:${c}`, new Set([t.id])) })
      })
    }
    return rows
  })
  const flip = (id: number | string) => { look.open = look.open.includes(id) ? look.open.filter(i => i !== id) : [...look.open, id]; keep() }
  function tap(e: MouseEvent, id: number) { if (!choosing) return; e.preventDefault(); sel = sel.includes(id) ? sel.filter(i => i !== id) : [...sel, id] }
  const stop = () => { choosing = false; sel = [] }
  async function undo() { if (!store.done?.run) return; try { await api.post(`/runs/${store.done.run}/undo`, {}); store.done = { run: null, said: 'Put back as it was' }; await load(true) } catch (e) { wrong = (e as Error).message } }
  const q = $derived(look.q.trim().toLowerCase())
  const also = (t: Tag) => (q && !t.name.toLowerCase().includes(q) ? t.aliases.find(a => a.toLowerCase().includes(q)) : undefined)
</script>
{#snippet name(t: Tag)}<a class="tname" href="#/tag/{t.id}" onclick={e => tap(e, t.id)}><b>{t.name}</b><small>{also(t) ? `also ${also(t)}` : `${num(t.scenes)} ${t.scenes === 1 ? 'scene' : 'scenes'}`}</small></a>{/snippet}
<div class="head"><h1>Tags {#if store.all && ready}<span class="n">{num(list.length)}</span>{/if}</h1>
  <div class="seg views" role="group" aria-label="View">{#each [['groups', 'Groups'], ['tree', 'Tree']] as const as [k, t] (k)}<button aria-pressed={look.view === k} onclick={() => { look.view = k; keep() }}>{t}</button>{/each}</div>
  <div class="chips"><Chips parts={tagParts()} /></div>
  {#if app.me?.can_edit}<a class="headb" href="#/tags/tidy"><Icon name="gear" /><span>Tidy up</span></a><button class="headb" class:on={choosing} title="Select several" aria-label="Select several" aria-pressed={choosing} onclick={() => (choosing ? stop() : (choosing = true))}><Icon name="check" /><span>Select</span></button>{/if}
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" value={look.sort} onchange={e => { look.desc = undefined; look.sort = e.currentTarget.value; keep() }}>{#each SORTS as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
  <button class="headb" aria-label={descending() ? 'Sort direction: descending' : 'Sort direction: ascending'} title="Reverse sort direction" onclick={reverse}><Icon name={descending() ? 'down' : 'up'} /></button>
</div>
{#if store.done}<div class="strip" role="status"><span>{store.done.said}</span>{#if store.done.run}<a class="do" href="#/changes/{store.done.run}">See what changed</a><button class="do" onclick={undo}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (store.done = null)}><Icon name="close" /></button></div>{/if}
{#if wrong || there.wrong}<p class="wrong" role="alert">{wrong || there.wrong}</p>{/if}
{#if store.all && ready}
  {#if look.view === 'groups'}
    {#if groups.length > 1}<div class="gbar" role="group" aria-label="Category">{#each [['', list.length], ...groups.map(([g, l]) => [g, l.length])] as [g, n] (g)}<button aria-pressed={look.group === g} onclick={() => { look.group = String(g); keep(); scrollTo(0, 0) }}>{g || 'All'}<i>{num(Number(n))}</i></button>{/each}</div>{/if}
    {#each groups.filter(([g]) => !look.group || look.group === g || !groups.some(x => x[0] === look.group)) as [g, l] (g)}{@const n = look.group || all12.includes(g) ? l.length : 12}
      <section class="tgroup"><h2>{g} <span class="n">{num(l.length)}</span>{#if l.length > n}<button class="every" onclick={() => (all12 = [...all12, g])}>Show all</button>{/if}</h2>
        <div class="tiles">{#each l.slice(0, n) as t (t.id)}<div class="tile" class:picked1={sel.includes(t.id)} data-id={t.id}>{@render name(t)}{#if t.moments}<span class="mks" title="Moments"><Icon name="marker" />{num(t.moments)}</span>{/if}</div>{/each}</div></section>
    {:else}<Empty text="No tags fit." />{/each}
  {:else}
    {#if store.all.tags.some(t => t.category)}<label class="tick bycat"><input type="checkbox" checked={look.bycat} onchange={e => { look.bycat = e.currentTarget.checked; keep() }} />Under their categories</label>{/if}
    <div class="tree" role="tree" aria-label="Tags">{#each tree as r (r.key)}
      {#if r.head}<div class="trow thead" role="treeitem" aria-selected="false" aria-expanded={r.open} style="--d:{r.depth}"><button class="twist" class:open={r.open} aria-label="{r.open ? 'Close' : 'Open'} {r.head.name}" onclick={() => flip(r.head!.id)}></button><button class="tname" onclick={() => flip(r.head!.id)}><b>{r.head.name}</b><small>{num(r.head.n)} {r.head.n === 1 ? 'tag' : 'tags'}</small></button></div>
      {:else if r.t}<div class="trow" class:dim={r.dim} class:picked1={sel.includes(r.t.id)} role="treeitem" aria-selected={sel.includes(r.t.id)} aria-expanded={r.kids ? r.open : undefined} style="--d:{r.depth}" data-id={r.t.id}>
        {#if r.kids}<button class="twist" class:open={r.open} aria-label="{r.open ? 'Close' : 'Open'} {r.t.name}" onclick={() => flip(r.t!.id)}></button>{:else}<span class="twist"></span>{/if}
        {@render name(r.t)}{#if r.t.children.length}<span class="tall1">{num(r.t.total)} with those below</span>{/if}{#if r.t.moments}<span class="mks"><Icon name="marker" />{num(r.t.moments)}</span>{/if}
      </div>{/if}{:else}<Empty text="No tags fit." />{/each}</div>
  {/if}
{/if}
{#if choosing}<div id="bulk" role="region" aria-label="Selected"><b>{sel.length ? `${num(sel.length)} selected` : 'Tap the tags you want'}</b>
  <div>{#if sel.length > 1}<button class="do" onclick={() => (act = 'merge')}>Merge</button>{/if}{#if sel.length}<button class="do" onclick={() => (act = 'move')}>Put under</button><button class="do" onclick={() => (act = 'category')}>Category</button><button class="do" onclick={() => (act = 'delete')}>Delete</button>{/if}</div>
  <button class="ex" aria-label="Stop selecting" onclick={stop}><Icon name="close" /></button></div>{/if}
{#if act}<TagAct what={act} ids={sel} close={() => (act = null)} done={(run, s) => { act = null; store.done = { run, said: s }; stop() }} />{/if}
