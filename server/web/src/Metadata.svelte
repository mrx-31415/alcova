<script lang="ts">
  import { GENDERS } from './lib/people'
  import { api, type Schemas } from './lib/api'
  import Icon from './Icon.svelte'
  import { num } from './lib/format'
  import { onDestroy } from 'svelte'
  /** Which services may be asked for details, and what happens with the answers. */
  let all = $state<Schemas['Known'][] | null>(null), set = $state<Schemas['Settings'] | null>(null), libraries = $state<Schemas['Library'][]>([]), open = $state(''), key = $state(''), address = $state(''), wrong = $state(''), note = $state(''), busy = $state(false)
  let sorted = $state<Schemas['Sorted'] | null>(null)
  // How often a database was moved: an answer asked for before that has the order from before, and may not put it back.
  let moves = 0
  const read = async () => {
    const at = moves, got = await Promise.all([api.get<Schemas['Known'][]>('/services'), api.get<Schemas['Settings']>('/settings'), api.get<Schemas['Library'][]>('/libraries'), api.get<Schemas['Sorted']>('/tags/categories')])
    ;[, set, libraries, sorted] = got; if (!dragging && at === moves) all = got[0]
  }
  async function save(f: () => Promise<unknown>, done = '') { wrong = note = ''; busy = true; try { await f(); note = done } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  save(read)
  const change = (c: Partial<Schemas['Settings']>) => save(async () => { set = await api.change<Schemas['Settings']>('/settings', c) })
  const keep = (endpoint: string) => save(async () => { await api.put('/services', { endpoint, key }); open = key = address = ''; await read() }, 'The key works, and is saved')
  const NEW = [['auto', 'Fill in'], ['ask', 'Ask me'], ['no', 'Do nothing']] as const, NAMES = [['add', 'Fill in'], ['ask', 'Only suggest'], ['no', "Don't search"]] as const
  type Gender = Schemas['Gender']
  const gender = (g: Gender, on: boolean) => change({ leave_out: on ? set!.leave_out.filter(x => x !== g) : [...set!.leave_out, g] })
  // Databases with a key are put in order by dragging their handle, or with the arrow keys on it.
  let dragging = $state(''), list = $state<HTMLElement>()
  const keyed = () => all!.filter(s => s.has_key)
  const place = (endpoint: string, to: number) => { const k = keyed(), from = k.findIndex(s => s.endpoint === endpoint); if (to < 0 || to >= k.length || to === from) return false; k.splice(to, 0, ...k.splice(from, 1)); moves++; all = [...k, ...all!.filter(s => !s.has_key)]; return true }
  const order = () => save(async () => { await api.put('/services/order', { endpoints: keyed().map(s => s.endpoint) }); await read() })
  // The row moves while it is dragged, which would lose a pointer captured by its handle, so the window follows it.
  function grab(e: PointerEvent, endpoint: string) { e.preventDefault(); dragging = endpoint; addEventListener('pointermove', drag); addEventListener('pointerup', drop); addEventListener('pointercancel', drop) }
  function drag(e: PointerEvent) {
    if (!dragging || !list) return
    const rows = [...list.querySelectorAll<HTMLElement>('[data-keyed]')], to = rows.findIndex(r => { const b = r.getBoundingClientRect(); return e.clientY >= b.top && e.clientY < b.bottom })
    if (to >= 0) place(dragging, to)
  }
  function drop() { removeEventListener('pointermove', drag); removeEventListener('pointerup', drop); removeEventListener('pointercancel', drop); if (dragging) { dragging = ''; order() } }
  function arrow(e: KeyboardEvent, endpoint: string) {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!d) return
    e.preventDefault(); e.stopPropagation()
    if (place(endpoint, keyed().findIndex(s => s.endpoint === endpoint) + d)) { order(); requestAnimationFrame(() => list?.querySelector<HTMLElement>(`[data-keyed="${CSS.escape(endpoint)}"] .grip`)?.focus()) }
  }
  // Linking runs in the background, so its progress is read again until it is done.
  let since = 0
  const sort = () => save(async () => { await api.post('/tags/categories', {}); since = Date.now(); await read() })
  const link = (endpoint: string) => save(async () => { await api.post('/services/link', { endpoint }); since = Date.now(); await read() })
  const tick = setInterval(() => { if (all?.some(s => s.linking) || sorted?.working || Date.now() - since < 15000) read().catch(() => {}) }, 2000)
  onDestroy(() => { clearInterval(tick); drop() })
  const status = (s: Schemas['Known']) => s.linking ? `Looking up… ${num(s.linking.done)} of ${num(s.linking.of)}` : s.unlinked ? `${num(s.unlinked)} ${s.unlinked === 1 ? "scene isn't" : "scenes aren't"} linked` : 'Every scene is linked'
  const MEANS = { auto: 'Looked up by themselves. Certain matches are filled in, the rest waits under New scenes.', ask: 'Looked up by themselves, but nothing is filled in until you say so.', no: 'Nothing is looked up until you ask for it.' }
</script>
{#snippet form(endpoint: string, name: string)}<form class="keyform" onsubmit={e => { e.preventDefault(); keep(endpoint || address) }}>
  {#if !endpoint}<label class="fld"><input aria-label="Address" placeholder="https://example.com/graphql" bind:value={address} required autocapitalize="off" spellcheck="false" /></label>{/if}
  <label class="fld"><input type="password" aria-label="API key for {name}" placeholder="API key" bind:value={key} required autocomplete="off" /></label>
  <div class="buttons"><button class="do main" disabled={busy}>{busy ? 'Trying it…' : 'Save key'}</button><button class="do" type="button" onclick={() => { open = key = '' }}>Cancel</button></div></form>{/snippet}
{#snippet seg(id: string, label: string, help: string, opts: readonly (readonly [string, string])[], now: string, f: (v: string) => void)}<div class="set1 tall" id="s-{id}"><div><h3>{label}</h3><p>{help}</p></div><div class="seg" role="group" aria-label={label}>{#each opts as [v, t] (v)}<button aria-pressed={v === now} onclick={() => f(v)}>{t}</button>{/each}</div></div>{/snippet}
{#snippet flip(id: string, label: string, help: string, on: boolean, f: (v: boolean) => void)}<div class="set1" id="s-{id}"><div><h3>{label}</h3>{#if help}<p>{help}</p>{/if}</div><button class="flip" role="switch" aria-checked={on} aria-label={label} onclick={() => f(!on)}><i></i></button></div>{/snippet}
<h2>Metadata</h2><p class="scope">For everyone on this server</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if all && set}
  <div class="sets keys1"><div class="set1 tall" id="s-databases"><div><h3>Databases</h3><p>The first with a certain match fills in the details, the others what it leaves empty. You find your key on your account page there.</p></div>
    <div class="lines" bind:this={list}>{#each all as s (s.endpoint)}<div data-keyed={s.has_key ? s.endpoint : undefined} class:lifted={dragging === s.endpoint}>{#if s.has_key && all.filter(x => x.has_key).length > 1}<button class="grip" aria-label="Move {s.name}" title="Drag to change the order" onpointerdown={e => grab(e, s.endpoint)} onkeydown={e => arrow(e, s.endpoint)}><Icon name="grip" /></button>{/if}<span><b>{s.name}</b><small>{s.has_key ? 'Key saved' : 'No key yet'}</small></span>{#if open !== s.endpoint}<button class="do" aria-label="{s.has_key ? 'Replace' : 'Add'} key for {s.name}" onclick={() => { open = s.endpoint; key = '' }}>{s.has_key ? 'Replace key' : 'Add key'}</button>{#if s.has_key}<button class="do" aria-label="Remove key for {s.name}" onclick={() => save(async () => { await api.delete('/services?endpoint=' + encodeURIComponent(s.endpoint)); await read() })}>Remove</button>{/if}{/if}</div>
      {#if open === s.endpoint}{@render form(s.endpoint, s.name)}{/if}{/each}</div>
    {#if open === 'other'}{@render form('', 'it')}{:else}<button class="do add" onclick={() => { open = 'other'; key = '' }}><Icon name="plus" />Another database</button>{/if}
    <p>They are sent fingerprints of your new files, and words from a file's name if it isn't known. Keys stay on this server.</p></div></div>
  {#if all.some(s => s.has_key)}<h2>Your library</h2>
  <div class="sets"><div class="set1 tall" id="s-link"><div><h3>Link scenes</h3><p>Asks a database about the scenes it doesn't know yet, by their fingerprints only. Those it is certain of are linked, and what is empty is filled in.</p></div>
    <div class="lines">{#each all.filter(s => s.has_key) as s (s.endpoint)}<div><span><b>{s.name}</b><small>{status(s)}</small>{#if s.linked && !s.linking}<small>Linked {num(s.linked.scenes)} {s.linked.scenes === 1 ? 'scene' : 'scenes'} last time</small>{/if}</span>
      {#if s.linked && !s.linking}<button class="do" aria-label="Undo linking at {s.name}" onclick={() => save(async () => { await api.post(`/runs/${s.linked!.run}/undo`, {}); await read() })}>Undo</button>{/if}
      {#if s.unlinked && !s.linking}<button class="do" aria-label="Link scenes at {s.name}" disabled={busy} onclick={() => link(s.endpoint)}>Link</button>{/if}</div>{/each}</div></div>
    {#if sorted}<div class="set1 tall" id="s-categories"><div><h3>Tag categories</h3><p>Groups the tags on a scene's page the way StashDB does, such as hair colour or position. Tags linked to a database get theirs by themselves.</p></div>
      <div class="lines"><div><span><b>{sorted.working ? 'Getting categories…' : `${num(sorted.sorted)} of ${num(sorted.tags)} tags have one`}</b>{#if sorted.categories}<small>In {num(sorted.categories)} categories</small>{/if}</span>
        {#if sorted.tags && !sorted.working}<button class="do" disabled={busy} onclick={sort}>Ask again</button>{/if}</div></div></div>{/if}</div>{/if}
  <h2>New files</h2>
  <div class="sets">
    {@render seg('new-files', 'When a scan finds new files', MEANS[set.new_files], NEW, set.new_files, v => change({ new_files: v as 'auto' }))}
    {@render seg('file-names', 'If only the name of the file fits', 'Needs two names or a date in it, and the same length.', NAMES, set.names, v => change({ names: v as 'add' }))}
    <div class="set1 tall" id="s-add-performers"><div><h3>Add performers who are</h3><p>Others are left out of the scenes that are filled in, also when they're in your library already.</p></div>
      <div class="genders">{#each GENDERS as [g, t] (g)}<label class="tick"><input type="checkbox" checked={!set.leave_out.includes(g)} onchange={e => gender(g, e.currentTarget.checked)} />{t}</label>{/each}</div></div>
    {@render flip('new-tags', "Add tags you don't have yet", 'They come along with the scenes that have them. While this is off, scenes only get tags your library has already.', set.new_tags, v => change({ new_tags: v }))}
    {#each libraries as l, i (l.id)}{@render flip('lookups' + (i || ''), `Look up scenes in ${l.name}`, '', l.lookups, v => save(async () => { await api.patch('/libraries/' + l.id, { lookups: v }); await read() }))}{/each}
  </div>
  <h2>Links</h2>
  <div class="sets">{@render flip('icons', 'Show the icons of linked sites', 'This server asks each site for its icon once and keeps it, so a site learns only that some server wanted its icon. Your browser never goes there.', set.link_icons, v => change({ link_icons: v }))}</div>
  <p class="mock">What you or someone else filled in is never replaced, and everything filled in here can be undone under <a href="#/new"><b>New scenes</b></a>.</p>
{/if}
