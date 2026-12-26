<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { learnPlugins, plugged } from './lib/plugged.svelte'
  import { findSettings } from './lib/settings'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  type Hits = Schemas['Hits']
  let q = $state(''), hits = $state.raw<Hits | null>(null), problem = $state(''), asked = $state(''), wait = 0, turn = 0, box: HTMLElement
  function open(d: HTMLDialogElement) {
    // The back button closes it, as people expect on a phone.
    history.pushState(null, '')
    const popped = () => { app.finding = false }
    d.showModal(); addEventListener('popstate', popped)
    return { destroy() { removeEventListener('popstate', popped); d.close() } }
  }
  learnPlugins()
  const close = () => history.back()
  const look = () => { clearTimeout(wait); wait = window.setTimeout(async () => {
    const me = ++turn, text = q.trim()
    if (!text) { hits = null; problem = asked = ''; return }
    try { const r = await api.get<Hits>('/search?limit=6&q=' + encodeURIComponent(text)); if (me === turn) { hits = r; asked = text; problem = ''; box.scrollTop = 0 } } catch (e) { if (me === turn) { problem = (e as Error).message; asked = text } }
  }, 110) }
  /** Leaves the search first, so that Back goes to the page before it. */
  const go = (f: () => void) => { turn++; addEventListener('popstate', () => { app.finding = false; f() }, { once: true }); history.back() }
  /** They come with the answer, though they are known at once: what is above them would push them down. One letter fits too many. */
  const settings = $derived(asked.length > 1 ? findSettings(asked, app.rights, plugged()) : [])
  /** Opening the setting that is open already shows it again, once Safari has put the page back where it was. */
  const set = (href: string) => go(() => { if (location.hash === href) setTimeout(() => dispatchEvent(new HashChangeEvent('hashchange')), 60); else location.hash = href })
  const none = $derived(hits && !settings.length && !hits.performers.length && !hits.tags.length && !hits.studios.length && !hits.scenes.total)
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
  <div class="ask"><Icon name="search" /><input id="fq" type="search" placeholder="Scenes, performers, tags, studios" aria-label="Search everything" autocomplete="off" enterkeyhint="search" autofocus bind:value={q} oninput={look} /><button id="fx" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div id="found" bind:this={box}>
    {#if problem}<p class="hint">Couldn't search: {problem}</p>
    {:else if !hits}<p class="hint">Type a title, a name, a tag or a setting. Other names count too.</p>
    {:else if none}<p class="hint">Nothing found for “{q.trim()}”.</p>
    {:else}
      {#if hits.performers.length}<section><h4>Performers</h4><div class="fps">{#each hits.performers as p (p.id)}<a class="fp" href="#/performer/{p.id}" onclick={e => { e.preventDefault(); go(() => (location.hash = '#/performer/' + p.id)) }}><Photo name={p.name} hash={p.picture} sizes="90px" /><span>{p.name}<small>{p.also ? 'also ' + p.also : num(p.scenes) + ' scenes'}</small></span></a>{/each}</div></section>{/if}
      {#each [['Tags', 'tags', hits.tags], ['Studios', 'studio', hits.studios]] as const as [name, kind, list] (kind)}{#if list.length}<section><h4>{name}</h4><div class="fts">{#each list as t (t.id)}<button class="ft" onclick={() => go(() => (kind === 'studio' ? (location.hash = '#/studio/' + t.id) : app.only({ kind, id: t.id, name: t.name })))}>{t.name}{#if t.also}<small>also {t.also}</small>{/if}<i>{num(t.scenes)}</i></button>{/each}</div></section>{/if}{/each}
      {#if hits.scenes.total}<section><h4>Scenes{#if hits.scenes.total > 6}<button class="every" onclick={() => { const w = q.trim(); go(() => app.words(w)) }}>All {num(hits.scenes.total)}</button>{/if}</h4><div class="fss">{#each hits.scenes.items as x (x.id)}<a class="fs" href="#/scene/{x.id}" onclick={e => { e.preventDefault(); go(() => (location.hash = '#/scene/' + x.id)) }}><span class="pic">{#if x.cover}<Picture hash={x.cover} sizes="150px" />{/if}</span><span><b>{x.title}</b><small>{[x.performers.slice(0, 3).map(p => p.name).join(', '), x.studio?.name].filter(Boolean).join(' · ')}</small></span></a>{/each}</div></section>{/if}
    {/if}
    {#if settings.length}<section class="fsets"><h4>Settings{#if settings.length > 4}<button class="every" onclick={() => { const w = asked; go(() => { app.setting = w; location.hash = '#/settings' }) }}>All {num(settings.length)}</button>{/if}</h4><div class="fts">{#each settings.slice(0, 4) as x (x.key)}<a class="ft" href={x.href} onclick={e => { e.preventDefault(); set(x.href) }}>{x.name}<small>{x.under}</small></a>{/each}</div></section>{/if}
  </div>
</dialog>
