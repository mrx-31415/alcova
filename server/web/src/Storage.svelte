<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { bytes, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Folders from './Folders.svelte'
  /** Where Alcova keeps the files it makes: together, or a folder for each kind. */
  type Kind = Schemas['StorageKind']
  const NAMES: Record<Kind, string> = { previews: 'Previews', small: 'Small pictures', pictures: 'Covers and photos', vectors: 'Visual index', archive: 'Copies of Stash' }
  let now = $state<Schemas['Storage'] | null>(null), sizes = $state<Schemas['StorageSize'][] | null>(null)
  let choosing = $state<Kind | 'all' | null>(null), wrong = $state(''), busy = $state(false), sure = $state(false)
  const moving = $derived(now?.moving && now.moving.state !== 'failed' ? now.moving : null)
  const together = $derived(now && now.folders.every(f => f.path === now!.folders[0].path) ? now.folders[0] : null)
  const away = $derived(now?.folders.filter(f => f.problem) ?? [])
  const total = $derived(sizes?.reduce((n, s) => n + s.bytes, 0))
  const size = (k: Kind) => { const s = sizes?.find(s => s.kind === k); return s && (s.files ? `${bytes(s.bytes)} in ${num(s.files)} ${s.files === 1 ? 'file' : 'files'}` : 'Nothing yet') }
  const measure = () => api.get<Schemas['StorageSize'][]>('/folders/sizes').then(s => (sizes = s)).catch(() => {})
  async function read() { try { now = await api.get<Schemas['Storage']>('/folders') } catch (e) { wrong = (e as Error).message } }
  $effect(() => { read(); measure() })
  // Follows the work, and what is there is counted again once it is done.
  let was = false
  $effect(() => { void app.jobs; read() })
  $effect(() => { const m = !!moving; if (was && !m) measure(); was = m })
  $effect(() => { if (!moving && !away.length) return; const t = setInterval(() => { if (!document.hidden) read() }, 3000); return () => clearInterval(t) })
  async function send(f: () => Promise<Schemas['Storage']>) { busy = true; wrong = ''; try { now = await f(); choosing = null; sure = false } finally { busy = false } }
  const put = (p: Partial<Schemas['StoragePlaces']>) => send(() => api.put<Schemas['Storage']>('/folders', p))
  const stop = async () => { await api.delete('/folders'); return api.get<Schemas['Storage']>('/folders') }
  const own = (k: Kind, path: string | null) => put({ ...Object.fromEntries(now!.folders.filter(f => f.chosen).map(f => [f.kind, f.path])), [k]: path })
  const tell = (p: Promise<void>) => { p.catch(e => (wrong = (e as Error).message)) }
  const SAY = 'Choose an empty folder. Alcova moves its files into it, and makes folders of its own there.'
</script>
{#snippet pick(k: Kind, about: string)}{@const f = now!.folders.find(f => f.kind === k)!}
    <div class="set1 tall" id="s-{k}"><div><h3>{NAMES[k]}</h3><p>{about}</p>{#if !together}<p class="path">{f.path}</p>{/if}{#if size(k)}<p>{size(k)}{f.room != null && !together ? `, ${bytes(f.room)} free` : ''}</p>{/if}</div>
      {#if choosing === k}<Folders say={SAY} choose={p => own(k, p)} cancel={() => (choosing = null)} />
      {:else if !moving}<div class="buttons"><button class="do" aria-label="Choose a folder for {NAMES[k].toLowerCase()}" disabled={busy || !!away.length} onclick={() => (choosing = k)}>Choose</button>{#if f.chosen}<button class="do" aria-label="{NAMES[k]} back to the data folder" disabled={busy || !!away.length} onclick={() => tell(own(k, null))}>Back to the data folder</button>{/if}</div>{/if}
    </div>
{/snippet}
<h2>Storage</h2><p class="scope">For everyone on this server</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if now}
  {#if away.length && !moving}<div class="sets"><div class="set1 tall"><div role="alert"><h3>A folder can't be reached</h3><p>{away[0].problem} No pictures are made until it is back. Nothing is lost by waiting.</p></div>
    <div class="buttons">{#if sure}<button class="do" disabled={busy} onclick={() => tell(send(() => api.post('/folders/without', {})))}>Go on without its files</button><button class="do" onclick={() => (sure = false)}>Cancel</button>{:else}<button class="do" onclick={() => (sure = true)}>It won't come back</button>{/if}</div>
    {#if sure}<p class="mock">Alcova keeps files in its data folder again. It can make previews again, but not every cover and photo. The old folder isn't changed.</p>{/if}</div></div>{/if}
  {#if now.moving}<div class="sets"><div class="set1 tall" role="status">
    {#if moving}<div><h3>Moving files</h3><p>{moving.state === 'waiting' ? 'It begins in a moment.' : `${moving.kind ? NAMES[moving.kind] : 'Counting'}${moving.of ? `, ${bytes(moving.done)} of ${bytes(moving.of)}` : ''}. Everything goes on working meanwhile.`}</p></div>
      {#if moving.of}<progress max={moving.of} value={moving.done} aria-label="Moving files"></progress>{/if}
      <div class="buttons"><button class="do" disabled={busy} onclick={() => tell(send(stop))}>Stop</button></div>
    {:else}<div><h3>The files weren't all moved</h3><p>{now.moving.error}. What wasn't moved is still used from where it was.</p></div>
      <div class="buttons"><button class="do" disabled={busy} onclick={() => tell(put(now!.set))}>Try again</button><button class="do" disabled={busy} onclick={() => tell(send(stop))}>Leave them there</button></div>{/if}
  </div></div>{/if}
  <div class="sets">
    <div class="set1 tall" id="s-all"><div><h3>Keep files in</h3><p>Everything Alcova makes{total == null ? '' : `, ${bytes(total)} now`}. It can be on another disk or a network disk.</p>
      <p class="path">{together ? together.path : 'More than one folder, see below'}</p>{#if together?.room != null}<p>{bytes(together.room)} free</p>{/if}</div>
      {#if choosing === 'all'}<Folders say={SAY} choose={p => put({ all: p })} cancel={() => (choosing = null)} />
      {:else if !moving}<div class="buttons"><button class="do" disabled={busy || !!away.length} onclick={() => (choosing = 'all')}>Choose a folder for everything</button>{#if now.folders.some(f => f.chosen)}<button class="do" disabled={busy || !!away.length} onclick={() => tell(put({}))}>Back to the data folder</button>{/if}</div>{/if}
    </div>
  </div>
  <h2>A folder for each</h2>
  <div class="sets">
    {@render pick('previews', 'Previews, timelines and clips of moments. They take the most room, and can be made again.')}
    {@render pick('small', 'What lists show. Quickest on a disk in this computer.')}
    {@render pick('pictures', 'As they came. Not all of them can be found again.')}
    {@render pick('vectors', 'What plugins saw in videos, to search by picture. Quickest on a disk in this computer.')}
    {@render pick('archive', 'Its database, as it was when it was copied.')}
  </div>
  <p class="mock">The database, settings, keys and plugins stay in {now.data}. A database on a network disk can break.</p>
{/if}
