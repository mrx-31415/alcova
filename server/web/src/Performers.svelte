<script lang="ts">
  import { GENDERS, hidden } from './lib/people'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Photo from './Photo.svelte'
  /** Everyone in the library, as cards with their photo, most scenes first. */
  const SORTS: [string, string][] = [['scenes', 'Most scenes'], ['name', 'Name'], ['rating', 'Rating'], ['age', 'Youngest'], ['added', 'Newest']]
  const KEPT = 'alcova.people'
  const was = (() => { try { return JSON.parse(sessionStorage[KEPT] ?? '{}') } catch { return {} } })()
  let q = $state<string>(was.q ?? ''), sort = $state<string>(was.sort ?? 'scenes'), loved = $state<boolean>(was.loved ?? false)
  let items = $state<Schemas['PersonCard'][] | null>(null), total = $state(0), wrong = $state(''), busy = false, end = $state<HTMLElement>()
  let everyone = $state(false)
  const off = $derived(hidden())
  const ask = () => `/performers?sort=${sort}${everyone ? '&gender=all' : ''}${q.trim() ? `&q=${encodeURIComponent(q.trim())}` : ''}${loved ? '&favorites=true' : ''}`
  let turn = 0
  async function read() {
    const me = ++turn
    sessionStorage[KEPT] = JSON.stringify({ q, sort, loved })
    try { const r = await api.get<Schemas['People']>(ask() + '&limit=60'); if (me === turn) { items = r.items; total = r.total; wrong = '' } } catch (e) { wrong = (e as Error).message }
  }
  let wait: ReturnType<typeof setTimeout>
  $effect(() => { void sort; void loved; void everyone; void off.length; read() })
  const type = () => { clearTimeout(wait); wait = setTimeout(read, 200) }
  async function more() {
    if (busy || !items || items.length >= total) return
    busy = true; const me = turn
    try { const r = await api.get<Schemas['People']>(ask() + `&offset=${items.length}&limit=60`); if (me === turn) items = [...items, ...r.items] } finally { busy = false }
  }
  $effect(() => {
    if (!end) return
    const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' })
    o.observe(end); return () => o.disconnect()
  })
  const sub = (p: Schemas['PersonCard']) => [p.age != null && (p.died ? `died at ${p.age}` : String(p.age)), `${num(p.scenes)} ${p.scenes === 1 ? 'scene' : 'scenes'}`].filter(Boolean).join(' · ')
</script>
<div class="head"><h1>Performers</h1>{#if items}<span class="n">{num(total)}</span>{/if}</div>
<div class="pbar">
  <input type="search" class="pq" placeholder="Find a performer" aria-label="Find a performer" autocomplete="off" bind:value={q} oninput={type} />
  <div class="seg" role="group" aria-label="Order">{#each SORTS as [k, t] (k)}<button aria-pressed={sort === k} onclick={() => (sort = k)}>{t}</button>{/each}</div>
  <button class="do" aria-pressed={loved} onclick={() => (loved = !loved)}>{loved ? '♥' : '♡'} Favourites</button>
</div>
{#if off.length}<p class="hint2 phid">{everyone ? 'Showing everyone.' : `Not showing ${GENDERS.filter(([g]) => off.includes(g)).map(([, t]) => t.toLowerCase()).join(', ')}.`} <button class="linkish" onclick={() => (everyone = !everyone)}>{everyone ? 'Hide them again' : 'Show everyone'}</button> · <a href="#/settings/people">Change</a></p>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if items}
  <div class="people">{#each items as p (p.id)}<a class="person" data-id={p.id} href="#/performer/{p.id}"><Photo name={p.name} hash={p.picture} sizes="(max-width:760px) 46vw, 220px" /><span class="name">{p.name}</span><span class="sub">{p.also ? `also ${p.also}` : sub(p)}</span>{#if p.my.rating}<span class="stars">★ {(p.my.rating / 10).toFixed(1).replace(/\.0$/, '')}</span>{/if}</a>{:else}<p class="end">{q || loved ? 'Nobody fits.' : 'No performers yet.'}</p>{/each}</div>
  <div class="end" bind:this={end}>{items.length < total ? '' : ''}</div>
{/if}
