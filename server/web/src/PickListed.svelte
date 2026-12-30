<script lang="ts">
  import { word } from './lib/answering'
  import { byTag, leaves, maybe, named, pairs, pathOf, type Item, type Link } from './lib/listed'
  import { treeOf, type Row } from './lib/tag-tree'
  import { byId, load, said, store } from './lib/tags.svelte'
  import { num } from './lib/format'
  import { api, type Schemas } from './lib/api'
  import Icon from './Icon.svelte'
  /** Chooses from a list of a plugin whose items can stand for tags: by name, or from the tree of either. */
  type Tag = Schemas['TagCard']
  let { title, items, now, choose, add, link, alone: may = false, marks = [], mark, grows = false }: { title: string; items?: Item[]; now?: string | null; choose: (id: string) => Promise<void>; add?: (request: string, name: string, tag?: number) => Promise<void>; link?: (all: Link[]) => Promise<void>; /** Whether one can be wanted without a tag */ alone?: boolean; /** What can be said of each with a switch */ marks?: { field: string; name: string }[]; mark?: (request: string, item: string, field: string, on: boolean) => Promise<void>; /** Only a button that adds to the list, as where the list itself is on the page */ grows?: boolean } = $props()
  let open = $state(false), typed = $state(''), view = $state<'yours' | 'tags'>('yours'), opened = $state<(string | number)[]>([]), busy = $state(false), wrong = $state(''), box = $state<HTMLDialogElement>(), field = $state<HTMLInputElement>()
  /** What is asked before something is linked, the item that is being given a tag, and those with the name of a tag. */
  let sure = $state<{ item: Item; tag: Tag; exact: boolean } | null>(null), giving = $state<Item | null>(null), checking = $state(false), loose = $state(false), not = $state<string[]>([])
  const failed = (e: unknown) => (wrong = (e as Error).message)
  load().catch(failed)
  $effect(() => { if (!open) return; box?.showModal(); if (matchMedia('(pointer: fine)').matches) field?.focus() })
  const tags = $derived(byId()), all = $derived(named(items ?? [], tags)), linked = $derived(byTag(all)), mine = $derived(leaves(all, tags)), same = $derived(link ? pairs(all.filter(i => !i.alone), store.all?.tags ?? []) : [])
  const notes = $derived(new Map((items ?? []).map(i => [i.id, i.note ?? ''])))
  const one = $derived(all.find(i => i.id === now)), its = $derived(one?.tag == null ? undefined : tags.get(one.tag))
  const q = $derived(typed.trim().toLowerCase()), byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name), full = (t: Tag) => [pathOf(t.id, tags), t.name].filter(Boolean).join(' › ')
  const how = $derived({ narrowed: !!q, open: opened, order: byName })
  const yours = $derived(open && !giving ? treeOf(mine, new Set(all.filter(i => i.name.toLowerCase().includes(q)).map(i => i.id)), { ...how, bycat: false }) : [])
  const MOST = 200
  const theirs = $derived(open && (q || view === 'tags' || giving) ? treeOf<Tag>(tags, new Set((store.all?.tags ?? []).filter(t => said(t, q)).map(t => t.id)), { ...how, bycat: true }) : [])
  // Those that stand for no tag, and have the name of none.
  const alone = $derived(link ? all.filter(i => i.tag == null && !i.alone && !same.some(p => p.item.id === i.id)).sort(byName) : [])
  const known = $derived(all.some(i => i.name.toLowerCase() === q))
  const requests = new Map<string, string>()
  /** The same thing again, after no answer came, is not a second one. */
  const request = (what: string) => { if (!requests.has(what)) requests.set(what, word()); return requests.get(what)! }
  function show(give: Item | null = null) { typed = ''; wrong = ''; sure = null; checking = loose = false; giving = give; view = all.length && !grows ? 'yours' : 'tags'; open = true }
  const close = () => (open = false)
  async function run(f: () => Promise<void>, ends = true) { if (busy) return; busy = true; wrong = ''; try { await f(); requests.clear(); if (ends) close() } catch (e) { failed(e) } finally { busy = false } }
  const make = (name: string, tag?: number) => run(() => add!(request(`new ${name} ${tag}`), name, tag))
  /** Makes the tag. If an answer was lost it is there already, and is the one that was meant. */
  async function tagOf(name: string) {
    const there = () => store.all?.tags.find(t => t.name.toLowerCase() === name.toLowerCase())?.id
    try { const r = await api.post<Schemas['TagMade']>('/tags', { name }); store.all = r.tags; return r.id }
    catch (e) { await load(true); const id = there(); if (id == null) throw e; return id }
  }
  const makeBoth = (name: string) => run(async () => { const tag = await tagOf(name); await add!(request(`new ${name} ${tag}`), name, tag) })
  /** A tag for one that was only here. From the list of those it goes back there. */
  const makeFor = (item: Item) => run(async () => { await link!([linking(item.id, await tagOf(item.name))]); if (!loose) await choose(item.id); giving = null }, !loose)
  const linking = (item: string, tag: number | null) => ({ request: request(`link ${item} ${tag}`), item, tag })
  const leave = (item: Item) => run(async () => { await link!([{ ...linking(item.id, null), request: request(`alone ${item.id}`), alone: true }]) }, false)
  const join = (item: Item, tag: Tag) => run(async () => { await link!([linking(item.id, tag.id)]); if (!loose) await choose(item.id); giving = null; typed = '' }, !loose)
  function take(t: Tag) {
    const has = linked.get(t.id)
    if (giving) { if (has) wrong = `${has.name} already stands for this tag`; else join(giving, t); return }
    if (has) { run(() => choose(has.id)); return }
    const m = link && maybe(t, all)
    if (m) sure = { ...m, tag: t }; else if (add) make(t.name, t.id)
  }
  const chosen = $derived(same.filter(p => !not.includes(p.item.id)))
  const linkAll = () => run(async () => { await link!(chosen.map(p => linking(p.item.id, p.tag.id))); checking = false }, false)
  const taken = (name: string) => !store.all || store.all.tags.some(t => t.name.toLowerCase() === name.trim().toLowerCase())
  const flip = (id: string | number) => (opened = opened.includes(id) ? opened.filter(i => i !== id) : [...opened, id])
  const note = (t: Tag) => { const has = linked.get(t.id); return has ? (has.name === t.name ? 'In the list' : `In the list as ${has.name}`) : q && !t.name.toLowerCase().includes(q) ? `also ${t.aliases.find(a => a.toLowerCase().includes(q))}` : '' }
</script>

{#snippet row(r: Row<{ id: string | number; name: string }>, small: string, on: boolean, press: () => void)}
  <div class="trow" class:dim={r.dim} role="treeitem" aria-selected={on} aria-expanded={r.kids ? r.open : undefined} style="--d:{r.depth}">
    {#if r.kids}<button type="button" class="twist" class:open={r.open} disabled={!!q} aria-label="{r.open ? 'Close' : 'Open'} {r.head?.name ?? r.t!.name}" onclick={() => flip(r.head?.id ?? r.t!.id)}></button>{:else}<span class="twist"></span>{/if}
    <button type="button" class="tname" disabled={busy} onclick={press}><b>{r.head?.name ?? r.t!.name}</b>{#if small}<small>{small}</small>{/if}</button>{#if on}<Icon name="check" />{/if}</div>
{/snippet}
{#snippet tagRows()}<div class="tree" role="tree" aria-label="Tags">{#each theirs.slice(0, MOST) as r (r.key)}{#if r.head}{@render row({ ...r, t: undefined }, `${num(r.head.n)} ${r.head.n === 1 ? 'tag' : 'tags'}`, false, () => flip(r.head!.id))}{:else}{@render row(r as Row<Tag>, note(r.t!), linked.get(r.t!.id)?.id === now && !!now, () => take(r.t!))}{/if}{/each}</div>
  {#if theirs.length > MOST}<p class="hint2">There are more. Type more of the name.</p>{:else if !theirs.length}<p class="hint2">{store.all ? 'No tag has that name' : 'Loading the tags'}</p>{/if}{/snippet}

{#if grows}<button type="button" class="do grow1" aria-haspopup="dialog" aria-label="Add to {title}" disabled={!items} onclick={() => show()}><Icon name="plus" />Add…</button>
{:else}<div class="one"><span class="what" id="pl-{title}">{title}</span>
  <button type="button" class="now" aria-haspopup="dialog" aria-label="{title}: {one?.name ?? 'choose'}" disabled={!items} onclick={() => show()}><b>{one?.name ?? 'Choose…'}</b><Icon name="down" /></button>
  {#if one && link}<p>{#if its}<span>Stands for the tag <a href="#/tag/{its.id}">{full(its)}</a></span><button type="button" class="lnk" disabled={busy} onclick={() => run(() => link!([linking(one!.id, null)]))}>Unlink</button>{:else if one.tag == null}<span>{one.alone ? 'Only here, without a tag' : 'Not linked to a tag'}</span><button type="button" class="lnk" onclick={() => show(one)}>Link…</button>{:else}<span>Its tag isn’t there any more, or you can’t see it</span>{/if}</p>{/if}
  {#if one && mark}{#each marks as m (m.field)}{@const is = !!one.marks?.includes(m.field)}<label class="tick"><input type="checkbox" checked={is} disabled={busy} onchange={() => run(() => mark!(request(`${m.field} ${one!.id} ${!is}`), one!.id, m.field, !is), false)} /><span>{m.name}</span></label>{/each}{/if}
  {#if wrong && !open}<p class="wrong" role="alert">{wrong}</p>{/if}
</div>{/if}
{#if open}<dialog id="edit" class="plist" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={giving ? `A tag for ${giving.name}` : title}>
  <div class="ehead"><h2>{giving ? `A tag for ${giving.name}` : checking ? 'The same as a tag?' : title}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    {#if sure}
      <p><b>{sure.item.name}</b> is in the list already. Is it the same as the tag <b>{full(sure.tag)}</b>?</p>
      <div class="acts"><button class="do main" disabled={busy} onclick={() => join(sure!.item, sure!.tag)}>Yes, link them</button>{#if !sure.exact && add}<button class="do" disabled={busy} onclick={() => make(sure!.tag.name, sure!.tag.id)}>No, add the tag</button>{/if}<button class="do" onclick={() => (sure = null)}>Back</button></div>
    {:else if checking}
      <p class="hint2">These have the same name as a tag. Take away the ones that mean something else.</p>
      <div class="same">{#each same as p (p.item.id)}<label class="tick"><input type="checkbox" checked={!not.includes(p.item.id)} onchange={() => (not = not.includes(p.item.id) ? not.filter(i => i !== p.item.id) : [...not, p.item.id])} /><span><b>{p.item.name}</b><small>{full(p.tag)}</small></span></label>{/each}</div>
      <div class="acts"><button class="do main" disabled={busy || !chosen.length} onclick={linkAll}>Link {num(chosen.length)}</button><button class="do" onclick={() => (checking = false)}>Back</button></div>
    {:else if loose && !giving}
      <p class="hint2">These are only here. Link one to a tag, make a tag for it, or {may ? 'keep it only here' : 'leave it as it is'}.</p>
      <div class="loose">{#each alone as i (i.id)}<div><b>{i.name}</b><span><button class="do" disabled={busy} aria-label="Link {i.name}" onclick={() => { giving = i; typed = ''; wrong = '' }}>Link…</button>{#if !taken(i.name)}<button class="do" disabled={busy} aria-label="Make the tag {i.name}" onclick={() => makeFor(i)}>Make a tag</button>{/if}{#if may}<button class="do" disabled={busy} aria-label="Keep {i.name} only here" onclick={() => leave(i)}>Only here</button>{/if}</span></div>{:else}<p class="hint2">None are left to go through.</p>{/each}</div>
      <button class="do" onclick={() => (loose = false)}>Back</button>
    {:else}
      <input class="find" type="text" bind:this={field} bind:value={typed} aria-label="Find a tag{giving ? '' : ' or one of the list'}" placeholder="Find by name" autocomplete="off" maxlength="100" />
      {#if giving}
        {#if !q && !taken(giving.name)}<button type="button" class="do new" disabled={busy} onclick={() => makeFor(giving!)}><Icon name="plus" />Make the tag “{giving.name}”</button>{/if}
        {@render tagRows()}{#if loose}<button class="do" onclick={() => { giving = null; typed = '' }}>Back</button>{/if}
      {:else}
        {#if !q}
          {#if same.length}<p class="strip2"><span>{num(same.length)} {same.length === 1 ? 'has' : 'have'} the same name as a tag.</span><button class="do" onclick={() => (checking = true)}>Check</button></p>{/if}
          {#if alone.length}<p class="strip2"><span>{num(alone.length)} {alone.length === 1 ? 'stands' : 'stand'} for no tag.</span><button class="do" onclick={() => (loose = true)}>Go through them</button></p>{/if}
          <div class="seg" role="group" aria-label="Choose from">{#each [['yours', `In the list ${num(all.length)}`], ['tags', 'All tags']] as const as [k, n] (k)}<button type="button" aria-pressed={view === k} onclick={() => (view = k)}>{n}</button>{/each}</div>
        {/if}
        {#if q || view === 'yours'}{#if q && yours.length}<h3>In the list</h3>{/if}
          <div class="tree" role="tree" aria-label="In the list">{#each yours as r (r.key)}{@render row(r, notes.get(String(r.t!.id)) ?? '', r.t!.id === now, () => run(() => choose(r.t!.id)))}{/each}</div>
          {#if !q && !all.length}<p class="hint2">Nothing yet. Choose one of your tags, or type a name of your own.</p>{/if}{/if}
        {#if q && add && !known}<div class="acts">{#if !taken(typed)}<button type="button" class="do main new" disabled={busy} onclick={() => makeBoth(typed.trim())}><Icon name="plus" />Add “{typed.trim()}” as a new tag</button>{/if}<button type="button" class="do new" disabled={busy} onclick={() => make(typed.trim())}>Add only here, without a tag</button></div>{/if}
        {#if q || view === 'tags'}{#if q}<h3>Tags</h3>{/if}{@render tagRows()}{/if}
      {/if}
    {/if}
  </div>
</dialog>{/if}

<style>
  .grow1 { display: inline-flex; align-items: center; gap: 6px; min-height: 44px; } .grow1 :global(svg) { width: 18px; height: 18px; }
  .one { display: grid; gap: 6px; flex: 1 1 260px; min-width: 0; max-width: 520px; } .what { font-weight: 600; font-size: 15px; } .one p { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; margin: 0; color: var(--dim); font-size: 14px; } .one a { color: var(--ink); }
  .tick { display: flex; align-items: center; gap: 10px; min-height: 40px; }
  .now { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 44px; padding: 0 12px; border-radius: calc(12px * var(--rs)); background: var(--up); text-align: left; } .now b { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-size: 16px; }
  .now :global(svg), .trow :global(svg) { flex: none; width: 18px; height: 18px; }
  .ebody > * + * { margin-top: 12px; } .find { width: 100%; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .strip2 { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 8px 8px 14px; border-radius: calc(12px * var(--rs)); background: var(--up); } .ebody h3 { font-size: 14px; color: var(--dim); font-weight: 600; }
  .trow .tname { flex: 1; align-items: center; min-height: 44px; text-align: left; } .trow .tname small { overflow: hidden; text-overflow: ellipsis; } .trow { padding-left: calc(var(--d) * 18px); padding-right: 8px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; } .new { display: inline-flex; align-items: center; gap: 8px; max-width: 100%; }
  .loose { display: grid; gap: 4px; } .loose > div { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 12px; min-height: 52px; } .loose b { min-width: 0; overflow-wrap: anywhere; font-weight: 600; } .loose span { display: flex; flex-wrap: wrap; gap: 8px; }
  .same { display: grid; gap: 2px; } .same label { display: flex; align-items: center; gap: 12px; min-height: 48px; } .same span { display: grid; min-width: 0; } .same small { color: var(--dim); overflow-wrap: anywhere; }
</style>
