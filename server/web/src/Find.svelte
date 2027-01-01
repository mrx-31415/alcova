<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { away, next } from './lib/away'
  import { num, time } from './lib/format'
  import { learnPlugins, plugged } from './lib/plugged.svelte'
  import { prepare, type Saved } from './lib/saved'
  import { findSettings, named } from './lib/settings'
  import { app } from './lib/state.svelte'
  import { tour } from './lib/tour.svelte'
  import { show } from './lib/way'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  type Hits = Schemas['Hits']
  let q = $state(''), moments = $state.raw<Schemas['MomentPage'] | null>(null), hits = $state.raw<Hits | null>(null), problem = $state(''), asked = $state(''), wait = 0, turn = 0, box: HTMLElement
  const shown = tour.at > 0
  function open(d: HTMLDialogElement) {
    if (shown) { show(d, true); return }
    // The back button closes it, as people expect on a phone.
    history.pushState(null, '')
    const popped = () => { app.finding = false }
    d.showModal(); addEventListener('popstate', popped)
    return { destroy() { removeEventListener('popstate', popped); d.close() } }
  }
  learnPlugins()
  // Few enough to have them all, so they are looked through here. One that can't be read is left out.
  let collections = $state.raw<Schemas['CollectionCard'][]>([]), filters = $state.raw<Saved[]>([])
  api.get<Schemas['CollectionCard'][]>('/collections').then(l => (collections = l), () => {})
  api.get<Saved[]>('/me/filters').then(l => (filters = l), () => {})
  const ON: Record<string, string> = { scenes: 'Scenes', markers: 'Moments', performers: 'Performers', tags: 'Tags', studios: 'Studios' }
  type Page = { name: string; under?: string; words?: string; href: string }
  const pages = $derived<Page[]>([
    { name: 'Scenes', words: 'videos all', href: '#/scenes' }, { name: 'Performers', words: 'people', href: '#/performers' }, { name: 'Moments', words: 'markers', href: '#/moments' },
    { name: 'Tags', href: '#/tags' }, { name: 'Studios', href: '#/studios' }, { name: 'Collections', words: 'groups playlists', href: '#/collections' }, { name: app.forYou, words: 'for you recommendations lists', href: '#/for-you' },
    ...(app.me?.can_edit ? [{ name: 'New scenes', under: 'Library', words: 'review look up', href: '#/new' }, { name: 'Health', under: 'Library', words: 'missing problems', href: '#/health' }, { name: 'Duplicates', under: 'Library', words: 'same copies', href: '#/health/duplicates' }, { name: 'Duplicate performers', under: 'Library', words: 'same person twice double merge duplicates', href: '#/health/duplicates/performers' }, { name: 'Files that can’t be read', under: 'Library', words: 'broken damaged corrupt unreadable failed', href: '#/health/unreadable' },
      { name: 'Changes', under: 'Library', words: 'history undo', href: '#/changes' }, { name: 'Tidy up tags', under: 'Tags', words: 'merge clean', href: '#/tags/tidy' }] : []),
    ...(app.me?.can_edit ? app.me.made_by.filter(m => m.kind === 'moments').map(m => ({ name: 'Results', under: m.name, words: m.name + ' found', href: '#/results' })) : []),
    ...(app.me?.pages ?? []).map(p => { const by = app.me?.made_by.find(m => m.plugin === p.plugin)?.name; return { name: p.name, under: by, words: by, href: `#/page/${p.plugin}/${p.id}` } }),
    ...(app.me?.screens ?? []).map(p => { const by = app.me?.made_by.find(m => m.plugin === p.plugin)?.name; return { name: p.name, under: by === p.name ? 'Plugin' : by, words: by, href: `#/screen/${p.plugin}/${p.id}` } }),
  ])
  const close = () => { if (shown) app.finding = false; else history.back() }
  /** While Alcova doesn't answer, such as when it restarts, it is asked again until it does. */
  let waits = $state<'' | 'again' | 'over'>('')
  const look = () => { unusable = ''; later(0, 110) }
  const later = (missed: number, ms: number) => { clearTimeout(wait); wait = window.setTimeout(() => seek(missed), ms) }
  $effect(() => () => { turn++; clearTimeout(wait) })
  async function seek(missed: number) {
    const me = ++turn, text = q.trim()
    if (!text) { hits = moments = null; problem = asked = waits = ''; return }
    // Asked together and shown together, or what comes later would push the rest away.
    const inside = api.post<Schemas['MomentPage']>('/moments/query', { q: text, limit: 4 }).catch(e => { if (away(e)) throw e; return null })
    try { const [r, m] = await Promise.all([api.get<Hits>('/search?limit=6&q=' + encodeURIComponent(text)), inside]); if (me === turn) { hits = r; moments = m; asked = text; problem = waits = ''; box.scrollTop = 0 } }
    catch (e) {
      if (me !== turn) return
      const ms = away(e) ? next(missed) : null
      // The first miss is often over before it can be read.
      if (ms != null) { if (missed) { waits = 'again'; problem = '' } later(missed + 1, ms) } else { waits = away(e) ? 'over' : ''; problem = waits ? '' : (e as Error).message }
      if (ms == null || missed) asked = text
    }
  }
  /** Leaves the search first, so that Back goes to the page before it. */
  const go = (f: () => void) => { turn++; addEventListener('popstate', () => { app.finding = false; f() }, { once: true }); history.back() }
  /** They come with the answer, though they are known at once: what is above them would push them down. One letter fits too many. */
  const settings = $derived(asked.length > 1 ? findSettings(asked, app.rights, plugged()) : [])
  /** Opening the setting that is open already shows it again, once Safari has put the page back where it was. */
  const set = (href: string) => go(() => { if (location.hash === href) setTimeout(() => dispatchEvent(new HashChangeEvent('hashchange')), 60); else location.hash = href })
  const theirs = $derived(asked ? named(asked, collections) : []), mine = $derived(asked ? named(asked, filters) : []), places = $derived(asked.length > 1 ? named(asked, pages) : [])
  /** Puts a saved filter on its page. One that can't be used says so here, before anything has changed. */
  let unusable = $state('')
  async function use(f: Saved) {
    unusable = ''
    const me = ++turn
    try {
      const show = await prepare(f), page = f.page === 'markers' ? 'moments' : f.page
      if (me !== turn) return
      go(() => {
        const there = () => { show(); scrollTo(0, 0) }
        if (location.hash === '#/' + page) there(); else { addEventListener('hashchange', there, { once: true }); location.hash = '#/' + page }
      })
    } catch (e) { if (me === turn) unusable = `Couldn't use “${f.name}”: ${(e as Error).message}` }
  }
  const none = $derived(hits && !settings.length && !theirs.length && !mine.length && !places.length && !moments?.total && !hits.performers.length && !hits.tags.length && !hits.studios.length && !hits.scenes.total)
  function keys(e: KeyboardEvent) {
    const a = [...box.querySelectorAll<HTMLElement>('a,button')], i = a.indexOf(document.activeElement as HTMLElement), typing = document.activeElement?.tagName === 'INPUT'
    if (e.key === 'ArrowDown') { e.preventDefault(); a[Math.min(a.length - 1, i + 1)]?.focus() }
    else if (e.key === 'ArrowUp') { e.preventDefault(); if (i <= 0) document.getElementById('fq')?.focus(); else a[i - 1].focus() }
    else if (e.key === 'Enter' && typing) { e.preventDefault(); a.find(x => !x.matches('.fsets .every'))?.click() }
  }
</script>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog id="find" aria-label="Search everything" use:open oncancel={e => { e.preventDefault(); close() }} onclick={e => { if (e.target === e.currentTarget) close() }} onkeydown={keys}>
  <!-- svelte-ignore a11y_autofocus -->
  <div class="ask"><Icon name="search" /><input id="fq" type="search" placeholder="Search everything" aria-label="Search everything" autocomplete="off" enterkeyhint="search" autofocus bind:value={q} oninput={look} /><button id="fx" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div id="found" bind:this={box}>
    {#if waits === 'again'}<p class="hint" role="status">Alcova doesn’t answer right now. Trying again…</p>
    {:else if waits}<p class="hint" role="alert">Alcova can’t be reached.</p><div class="fts"><button class="ft" onclick={() => { waits = 'again'; later(1, 0) }}>Try again</button></div>
    {:else if problem}<p class="hint">Couldn't search: {problem}</p>
    {:else if !hits}<p class="hint">Type a title, a name, a tag, a page or a setting. Other names count too.</p>
    {:else if none}<p class="hint">Nothing found for “{q.trim()}”.</p>
    {:else}
      {#if hits.performers.length}<section><h4>Performers</h4><div class="fps">{#each hits.performers as p (p.id)}<a class="fp" href="#/performer/{p.id}" onclick={e => { e.preventDefault(); go(() => (location.hash = '#/performer/' + p.id)) }}><Photo name={p.name} hash={p.picture} sizes="90px" /><span>{p.name}<small>{p.also ? 'also ' + p.also : num(p.scenes) + ' scenes'}</small></span></a>{/each}</div></section>{/if}
      {#each [['Tags', 'tags', hits.tags], ['Studios', 'studio', hits.studios]] as const as [name, kind, list] (kind)}{#if list.length}<section><h4>{name}</h4><div class="fts">{#each list as t (t.id)}<button class="ft" onclick={() => go(() => (kind === 'studio' ? (location.hash = '#/studio/' + t.id) : app.only({ kind, id: t.id, name: t.name })))}>{t.name}{#if t.also}<small>also {t.also}</small>{/if}<i>{num(t.scenes)}</i></button>{/each}</div></section>{/if}{/each}
      {#if theirs.length}<section><h4>Collections{#if theirs.length > 6}<button class="every" onclick={() => { const w = asked; go(() => { app.collection = w; location.hash = '#/collections' }) }}>All {num(theirs.length)}</button>{/if}</h4><div class="fts">{#each theirs.slice(0, 6) as c (c.id)}<a class="ft" href="#/collection/{c.id}" onclick={e => { e.preventDefault(); set(`#/collection/${c.id}`) }}>{c.name}<i>{num(c.scenes)}</i></a>{/each}</div></section>{/if}
      {#if mine.length}<section><h4>Saved filters</h4><div class="fts">{#each mine as f (f.id)}<button class="ft" onclick={() => use(f)}>{f.name}<small>{ON[f.page] ?? f.page}</small></button>{/each}</div>{#if unusable}<p class="hint" role="alert">{unusable}</p>{/if}</section>{/if}
      {#if hits.scenes.total}<section><h4>Scenes{#if hits.scenes.total > 6}<button class="every" onclick={() => { const w = q.trim(); go(() => app.words(w)) }}>All {num(hits.scenes.total)}</button>{/if}</h4><div class="fss">{#each hits.scenes.items as x (x.id)}<a class="fs" href="#/scene/{x.id}" onclick={e => { e.preventDefault(); go(() => (location.hash = '#/scene/' + x.id)) }}><span class="pic">{#if x.cover}<Picture hash={x.cover} sizes="150px" />{/if}</span><span><b>{x.title}</b><small>{[x.performers.slice(0, 3).map(p => p.name).join(', '), x.studio?.name].filter(Boolean).join(' · ')}</small></span></a>{/each}</div></section>{/if}
      {#if moments?.total}<section><h4>Moments{#if moments.total > moments.items.length}<button class="every" onclick={() => { const w = asked; go(() => app.words(w, 'moments')) }}>All {num(moments.total)}</button>{/if}</h4><div class="fts">{#each moments.items as m (m.id)}<a class="ft" href="#/scene/{m.scene.id}/{Math.floor(m.seconds)}" onclick={e => { e.preventDefault(); set(`#/scene/${m.scene.id}/${Math.floor(m.seconds)}`) }}>{m.title}<small>{m.scene.title}</small><i>{time(m.seconds)}</i></a>{/each}</div></section>{/if}
    {/if}
    {#if places.length}<section class="fpages"><h4>Pages</h4><div class="fts">{#each places.slice(0, 6) as p (p.href)}<a class="ft" href={p.href} onclick={e => { e.preventDefault(); set(p.href) }}>{p.name}{#if p.under}<small>{p.under}</small>{/if}</a>{/each}</div></section>{/if}
    {#if settings.length}<section class="fsets"><h4>Settings{#if settings.length > 4}<button class="every" onclick={() => { const w = asked; go(() => { app.setting = w; location.hash = '#/settings' }) }}>All {num(settings.length)}</button>{/if}</h4><div class="fts">{#each settings.slice(0, 4) as x (x.key)}<a class="ft" href={x.href} onclick={e => { e.preventDefault(); set(x.href) }}>{x.name}<small>{x.under}</small></a>{/each}</div></section>{/if}
  </div>
</dialog>
