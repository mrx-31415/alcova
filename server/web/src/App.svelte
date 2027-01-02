<script lang="ts">
  import Backdrop from './Backdrop.svelte'
  import { untrack } from 'svelte'
  import PeoplePanel from './PeoplePanel.svelte'
  import { people } from './lib/people.svelte'
  import { peopleParts, studioParts, tagParts } from './lib/picked.svelte'
  import { look } from './lib/tags.svelte'
  import Performer from './Performer.svelte'
  import Moments from './Moments.svelte'
  import Moods from './Moods.svelte'
  import MoodBar from './MoodBar.svelte'
  import MoodMenu from './MoodMenu.svelte'
  import { profiles } from './lib/profiles.svelte'
  import { moods } from './lib/moods.svelte'
  import Performers from './Performers.svelte'
  import Tag from './Tag.svelte'
  import Collection from './Collection.svelte'
  import Collections from './Collections.svelte'
  import Studio from './Studio.svelte'
  import Studios from './Studios.svelte'
  import Duplicates from './Duplicates.svelte'
  import Unreadable from './Unreadable.svelte'
  import Sharper from './Sharper.svelte'
  import ForYou from './ForYou.svelte'
  import PluginPage from './PluginPage.svelte'
  import OfferMenu from './OfferMenu.svelte'
  import Screen from './Screen.svelte'
  import Library from './Library.svelte'
  import Tags from './Tags.svelte'
  import TagsPanel from './TagsPanel.svelte'
  import StudiosPanel from './StudiosPanel.svelte'
  import Tidy from './Tidy.svelte'
  import Changes from './Changes.svelte'
  import Results from './Results.svelte'
  import Review from './Review.svelte'
  import { chosen, parts } from './lib/filter'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { still } from './lib/still'
  import { forget, listen as warmLinks } from './lib/pages'
  import { icon } from './lib/screens'
  import { timePages } from './lib/timing'
  import Door from './Door.svelte'
  import Find from './Find.svelte'
  import Icon from './Icon.svelte'
  import Logo from './Logo.svelte'
  import Panel from './Panel.svelte'
  import Scene from './Scene.svelte'
  import Saving from './Saving.svelte'
  import Scenes from './Scenes.svelte'
  import Setup from './Setup.svelte'
  import ReviewTour from './ReviewTour.svelte'
  import Settings from './Settings.svelte'
  import Tour from './Tour.svelte'
  import { tour } from './lib/tour.svelte'
  import type { Trouble } from './lib/trouble'
  // A page starts loading when its link is pressed, a few hundred milliseconds before it opens.
  warmLinks()
  // When the library changes, by a scan or someone else, pages are asked again.
  $effect(() => { void app.revision; forget() })
  const timed = $derived(!!app.me?.timings)
  $effect(() => { if (timed) return timePages(() => app.page === 'settings' && app.path[1] ? 'settings/' + app.path[1] : app.page) })
  const root = document.documentElement
  let total = $state<number | null>(null), q = $state(app.view.q), wait = 0
  // The filters of the list shown; elsewhere the scenes' own, which Filter opens.
  const listed = $derived(app.page === 'performers' ? 'performers' : app.page === 'tags' && !app.path[1] ? 'tags' : app.page === 'studios' ? 'studios' : 'scenes')
  const n = $derived(listed === 'tags' ? tagParts().length : listed === 'studios' ? studioParts().length : listed === 'performers' ? peopleParts().length : chosen(app.view).reduce((n, s) => n + parts(s).length, 0)), inside = $derived(!!app.me)
  let why = $state<Trouble | null>(null), momentsWhy = $state<Trouble | null>(null), peopleTotal = $state<number | null>(null), momentsTotal = $state<number | null>(null), tagsTotal = $state<number | null>(null), studiosTotal = $state<number | null>(null)
  function filter() { if (app.page === 'tag' || (app.page === 'tags' && app.path[1])) { addEventListener('hashchange', () => (app.panel = true), { once: true }); location.hash = '#/tags'; return } if (listed !== 'scenes' || app.page === 'scenes' || app.page === 'moments') app.panel = !app.panel; else { addEventListener('hashchange', () => (app.panel = true), { once: true }); location.hash = '#/scenes' } }
  app.enter()
  // Someone else on this tab has other moods and profiles.
  let whose: number | null = null
  $effect(() => { const id = app.me?.profile ?? null; untrack(() => { if (id === whose) return; if (whose != null) { moods.clear(); profiles.clear() } whose = id; void moods.load(); if (id != null) profiles.load().catch(() => { /* the menu asks again */ }) }) })
  history.scrollRestoration = 'manual'
  $effect(() => { root.dataset.page = app.page === 'tags' && app.path[1] ? 'tidy' : app.page; root.classList.toggle('open', app.panel && (app.page === 'scenes' || app.page === 'moments' || listed !== 'scenes')) })
  // What a phone draws around the page, such as the bar with the time, gets the page's colour.
  $effect(() => { void [device.dark, device.theme, device.custom]; document.querySelector('meta[name=theme-color]')?.setAttribute('content', getComputedStyle(root).backgroundColor) })
  $effect(() => { q = app.view.q })
  const type = () => { clearTimeout(wait); wait = window.setTimeout(() => { if (app.page === 'scenes' || app.page === 'moments') { app.view.q = q.trim(); app.changed() } else app.words(q.trim()) }, 160) }
  /** What the search in the bar looks through: the list on the page, else the scenes. */
  const bar = $derived.by((): { asks: string; words: string; type: (v: string) => void } => {
    // A shorter list starts at its top.
    const list = (f: (v: string) => void) => (v: string) => { f(v); scrollTo(0, 0) }
    if (app.page === 'settings') return { asks: 'Find a setting', words: app.setting, type: v => { app.setting = v } }
    if (app.page === 'performers') return { asks: 'Find a performer', words: people.q, type: list(v => { people.q = v }) }
    if (here === 'tags') return { asks: 'Find a tag', words: look.q, type: list(v => { look.q = v }) }
    if (app.page === 'studios') return { asks: 'Find a studio', words: app.studio, type: list(v => { app.studio = v }) }
    if (app.page === 'collections') return { asks: 'Find a collection', words: app.collection, type: list(v => { app.collection = v }) }
    return { asks: app.page === 'moments' ? 'Search moments' : 'Search scenes', words: q, type: v => { q = v; type() } }
  })
  const sfw = () => device.set('sfw', !device.sfw)
  // Once opened, a list stays behind the other pages, and comes back at once where it was.
  const LISTS = ['results', 'scenes', 'performers', 'moments', 'tags', 'studios', 'collections']
  const here = $derived(app.page === 'tags' && app.path[1] === 'tidy' && app.me?.can_edit ? 'tags/tidy' : app.page)
  const opened = $state<Record<string, boolean>>({ scenes: true })
  $effect(() => { if (LISTS.includes(here)) opened[here] = true })
  // Pressing its link starts making it, a little before the page changes.
  $effect(() => {
    const f = (e: PointerEvent) => { const h = (e.target as Element | null)?.closest?.('a[href^="#/"]')?.getAttribute('href')?.slice(2); if (h && LISTS.includes(h)) opened[h] = true }
    addEventListener('pointerdown', f, { capture: true, passive: true }); return () => removeEventListener('pointerdown', f, { capture: true })
  })
  const ys: Record<string, number> = {}
  $effect(() => { const f = () => { if (LISTS.includes(here)) ys[here] = scrollY }; addEventListener('scroll', f, { passive: true }); return () => removeEventListener('scroll', f) })
  let last = untrack(() => here)
  $effect.pre(() => { if (here !== last && LISTS.includes(last)) ys[last] = scrollY })
  $effect(() => { const p = here; if (p !== last) { last = p; scrollTo(0, ys[p] ?? 0) } })
  function keys(e: KeyboardEvent) {
    if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === 'KeyS') { e.preventDefault(); sfw(); return }
    if (!inside || app.finding) return
    if ((e.ctrlKey || e.metaKey) && e.key === 'k') { e.preventDefault(); app.finding = true }
    else if (e.key === 'Escape' && !(e.target as Element)?.closest?.('.saved:has([aria-expanded=true]), .ffind:not(:placeholder-shown), .cnd-in')) app.panel = false
    else if (e.key === '/' && !/INPUT|SELECT|TEXTAREA/.test(document.activeElement?.tagName ?? '')) { e.preventDefault(); document.getElementById('q')?.focus() }
  }
  // The player has its own button for this.
  $effect(() => { addEventListener('sfw', sfw); return () => removeEventListener('sfw', sfw) })
  /** A new server is set up first: from the link it printed, until its last step is done. */
  const guided = $derived(app.setting_up || (inside ? !!app.me?.setup : !app.trouble && !!app.status?.needs_setup && app.page === 'setup' && !!app.path[1]))
  const working = $derived(app.me?.administrator && !!app.jobs?.running.length)
  const shut = () => document.getElementById('menu')?.hidePopover()
  const MODES = [['dark', 'Dark', 'Dark colours'], ['light', 'Light', 'Light colours'], ['auto', 'Auto', 'Like the device']] as const
  /** The plugin that makes the lists for you, if one is on. */
  const lister = $derived(app.me?.made_by.find(m => m.kind === 'recommendations'))
  /** One line for each plugin with something to open. Its other pages are reached from there. */
  const plugins = $derived.by(() => {
    const all = lister ? [{ plugin: lister.plugin, name: lister.name, href: '#/for-you', icon: 'heart' }] : []
    for (const p of app.me?.pages ?? []) if (!all.some(a => a.plugin === p.plugin)) all.push({ plugin: p.plugin, name: app.me?.made_by.find(m => m.plugin === p.plugin)?.name ?? p.name, href: `#/page/${p.plugin}/${p.id}`, icon: 'chart' })
    for (const s of app.me?.screens ?? []) if (!all.some(a => a.plugin === s.plugin)) all.push({ plugin: s.plugin, name: app.me?.made_by.find(m => m.plugin === s.plugin)?.name ?? s.name, href: `#/screen/${s.plugin}/${s.id}`, icon: icon(s.icon) })
    if (app.me?.can_edit) for (const m of app.me.made_by) if (m.kind === 'moments' && !all.some(a => a.plugin === m.plugin)) all.push({ plugin: m.plugin, name: m.name, href: '#/results', icon: 'check' })
    return all
  })
  /** In how many scenes something a plugin found waits for an answer. */
  let toCheck = $state(0)
  const checks = async () => { if (app.me?.can_edit && app.me.made_by.some(m => m.kind === 'moments')) try { toCheck = (await api.get<Schemas['FoundWaiting']>('/moments/found?limit=0')).total } catch { /* the next time it opens counts again */ } }
  /** Programs of plugins rest when nobody asks them anything. Whoever opens the menu may open one next, so they get ready meanwhile. */
  const ready = () => { for (const p of new Set(app.me?.screens.map(s => s.plugin))) api.post(`/plugins/${p}/start`, {}).catch(() => { /* the page says so if it doesn't work there either */ }) }
  // On wide screens the menu opens under the Menu button, wherever that is. On phones it sits above the dock.
  const place = (e: ToggleEvent) => {
    const m = e.currentTarget as HTMLElement, b = document.querySelector<HTMLElement>('.menub')
    if (e.newState === 'open') { checks(); ready() }
    if (e.newState !== 'open' || !b?.offsetParent) { m.style.left = m.style.top = ''; return }
    const r = b.getBoundingClientRect(), w = parseFloat(getComputedStyle(m).width) || 230
    m.style.left = Math.max(12, Math.min(r.left, innerWidth - w - 12)) + 'px'; m.style.top = r.bottom + 8 + 'px'
  }
  const behind = $derived(device.trying ?? device)
</script>
<svelte:window onkeydowncapture={keys} />
{#snippet workLink(label: boolean)}
  <a class="work-link" href="#/settings/work" aria-label="Background work is running" title="Background work is running" aria-current={app.page === 'settings' && app.path[1] === 'work' ? 'page' : undefined}><Icon name="work" />{#if label}Work{/if}</a>
{/snippet}
{#if !['theme', 'plain', 'grain'].includes(behind.behind)}<Backdrop kind={behind.behind} tune={behind.tune} />{/if}
{#if guided}<Setup />
{:else if !inside}{#if app.status || app.trouble}<Door />{/if}
{:else}
  <header id="bar">
    {#if working}<a class="logo working" href="#/settings/work" aria-label="Alcova, work is running" title="Background work is running"><Logo /></a>{:else}<a class="logo" href="#/scenes" aria-label="Alcova, scenes"><Logo /></a>{/if}
    <nav class="pages"><a href="#/scenes" aria-current={app.page === 'scenes' ? 'page' : undefined}><Icon name="scenes" /><span>Scenes</span></a><a href="#/performers" aria-current={app.page === 'performers' || app.page === 'performer' ? 'page' : undefined}><Icon name="people" /><span>Performers</span></a><a class="wide1" href="#/moments" aria-current={app.page === 'moments' ? 'page' : undefined}><Icon name="marker" /><span>Moments</span></a><a class="wide1" href="#/tags" aria-current={app.page === 'tags' || app.page === 'tag' ? 'page' : undefined}><Icon name="tag" /><span>Tags</span></a><a class="wide0" href="#/studios" aria-current={app.page === 'studios' || app.page === 'studio' ? 'page' : undefined}><Icon name="studio" /><span>Studios</span></a><a class="wide2" href="#/collections" aria-current={app.page === 'collections' || app.page === 'collection' ? 'page' : undefined}><Icon name="collection" /><span>Collections</span></a>{#if app.me?.can_edit && app.fresh}<a href="#/new" aria-current={app.page === 'new' ? 'page' : undefined}><Icon name="new" /><span>New</span><i class="newn">{app.fresh > 99 ? '99+' : app.fresh}</i></a>{/if}<button popovertarget="menu" class="menub"><span>Menu</span></button></nav>
    <button id="all" class="icon" aria-label="Search everything" title="Search everything (Ctrl K)" onclick={() => (app.finding = true)}><Icon name="search" /><span>Search everything</span></button>
    <label class="search"><Icon name="search" /><input id="q" type="search" placeholder={bar.asks} aria-label={bar.asks} autocomplete="off" bind:value={() => bar.words, v => bar.type(v)} /></label>
    <MoodMenu />
    <button class="icon sfwb" aria-label="SFW mode" title="SFW mode (Alt S)" aria-pressed={device.sfw} onclick={sfw}><Icon name={device.sfw ? 'hide' : 'show'} /></button>
    <button id="filter" class="icon" aria-expanded={app.panel} aria-controls="side" onclick={filter}><Icon name="filter" /><span>Filter</span>{#if n}<i id="count">{n}</i>{/if}</button>
  </header>
  <div id="frame">
    <aside id="side" aria-label="Filters" use:still onscroll={e => e.currentTarget.classList.toggle('scrolled', e.currentTarget.scrollTop > 2)} hidden={app.page !== 'scenes' && app.page !== 'moments' && listed === 'scenes'}>{#key moods.turn}{#if app.page === 'performers'}<PeoplePanel total={peopleTotal} />{:else if listed === 'tags'}<TagsPanel total={tagsTotal} />{:else if listed === 'studios'}<StudiosPanel total={studiosTotal} />{:else if app.page === 'moments'}<Panel total={momentsTotal} trouble={momentsWhy} />{:else}<Panel {total} trouble={why} />{/if}{/key}</aside>
    <main id="main">
      <ReviewTour />
      <MoodBar />
      <!-- Another mood is another library to these. -->
      {#key moods.turn}
      <div hidden={here !== 'scenes'}><Scenes bind:total bind:why /></div>
      {#if opened.performers}<div hidden={here !== 'performers'}><Performers bind:total={peopleTotal} visible={here === 'performers'} /></div>{/if}
      {#if opened.moments}<div hidden={here !== 'moments'}><Moments bind:total={momentsTotal} bind:why={momentsWhy} visible={here === 'moments'} /></div>{/if}
      {#if opened.tags}<div hidden={here !== 'tags'}><Tags bind:total={tagsTotal} visible={here === 'tags'} /></div>{/if}
      {#if opened.studios}<div hidden={here !== 'studios'}><Studios bind:total={studiosTotal} visible={here === 'studios'} /></div>{/if}
      {#if opened.collections}<div hidden={here !== 'collections'}><Collections visible={here === 'collections'} /></div>{/if}
      {/key}
      {#if app.page === 'scene'}<Scene id={+app.path[1]} />{:else if app.page === 'moods'}<Moods />{:else if app.page === 'settings'}<Settings />{:else}{#key moods.turn}{#if app.page === 'performer'}{#key app.path[1]}<Performer id={+app.path[1]} />{/key}{:else if app.page === 'changes' && app.path[1] && app.me?.can_edit}<Changes />{:else if app.page === 'results' && app.path[1] === 'unsure' && app.me?.can_edit}{#key app.path[2]}<Review scene={+app.path[2] || null} />{/key}{:else if app.page === 'results' && app.path[1] === 'sharper' && app.me?.can_edit}<Sharper />{:else if app.page === 'results' && app.me?.can_edit}<Results />{:else if app.page === 'tags' && app.path[1] === 'tidy' && app.me?.can_edit}<Tidy />{:else if app.page === 'tag'}{#key app.path[1]}<Tag id={+app.path[1]} />{/key}{:else if app.page === 'health' && app.path[1] === 'duplicates' && app.me?.can_edit}<Duplicates />{:else if app.page === 'health' && app.path[1] === 'unreadable' && app.me?.can_edit}<Unreadable />{:else if app.page === 'health' || (['new', 'changes'].includes(app.page) && app.me?.can_edit)}<Library />{:else if app.page === 'for-you'}<ForYou />{:else if app.page === 'page'}<PluginPage plugin={app.path[1]} id={app.path[2]} />{:else if app.page === 'screen'}{#key `${app.path[1]} ${app.path[2]}`}<Screen plugin={app.path[1]} id={app.path[2]} />{/key}{:else if app.page === 'studio'}{#key app.path[1]}<Studio id={+app.path[1]} />{/key}{:else if app.page === 'collection'}{#key app.path[1]}<Collection id={+app.path[1]} />{/key}{/if}{/key}{/if}
    </main>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div id="veil" onclick={() => (app.panel = false)}></div>
  <nav id="dock">
    <a href="#/scenes" aria-current={app.page === 'scenes' ? 'page' : undefined}><Icon name="scenes" />Scenes</a>
    <a href="#/performers" aria-current={app.page === 'performers' || app.page === 'performer' ? 'page' : undefined}><Icon name="people" />Performers</a>
    <button id="dsearch" onclick={() => (app.finding = true)}><Icon name="search" />Search</button>
    <button id="dfilter" onclick={filter}><Icon name="filter" />Filter{#if n}<i id="dcount">{n}</i>{/if}</button>
    {#if working}{@render workLink(true)}{/if}
    <button popovertarget="menu"><Icon name="menu" />Menu{#if app.me?.can_edit && app.fresh}<i class="newn dot" aria-label="{app.fresh} new"></i>{/if}</button>
  </nav>
  {#if app.finding}<Find />{/if}
  <OfferMenu />
  <Saving />
  <div id="menu" popover onbeforetoggle={place}>
    <section class="browse" class:narrow2={!!lister} aria-label="Browse"><h2>Browse</h2><div>
      {#if !lister}<a href="#/for-you" onclick={shut}><Icon name="heart" /><span>{app.forYou}</span></a>{/if}
      <a class="narrow1" href="#/moments" onclick={shut}><Icon name="marker" /><span>Moments</span></a>
      <a class="narrow1" href="#/tags" onclick={shut}><Icon name="tag" /><span>Tags</span></a>
      <a class="phone1 narrow0" href="#/studios" onclick={shut}><Icon name="studio" /><span>Studios</span></a>
      <a class="narrow2" href="#/collections" onclick={shut}><Icon name="collection" /><span>Collections</span></a>
    </div></section>
    {#if plugins.length}<section aria-label="Plugins"><h2>Plugins</h2>{#each plugins as p (p.plugin)}<a href={p.href} onclick={shut}><Icon name={p.icon} /><span>{p.name}</span>{#if p.href === '#/results' && toCheck}<small>{num(toCheck)} to check</small>{/if}</a>{/each}</section>{/if}
    <section class="mline" aria-label="Library and settings">
      {#if app.me?.can_edit}<a href={app.fresh ? '#/new' : '#/health'} onclick={shut}><Icon name="library" /><span>Library</span>{#if app.fresh}<i class="newn phone1" aria-label="{app.fresh} new">{app.fresh > 99 ? '99+' : app.fresh}</i>{/if}</a>{/if}
      <a href="#/settings" onclick={shut}><Icon name="gear" /><span>Settings</span></a>
    </section>
    <!-- What these change shows behind the menu, so it stays open. -->
    <div class="qset">
      <div class="seg" role="group" aria-label="Colours">{#each MODES as [k, name, title] (k)}<button aria-pressed={device.mode === k} {title} onclick={() => device.set('mode', k)}>{name}</button>{/each}</div>
      <button class="sfwb" aria-label="SFW mode" title="SFW mode (Alt S)" aria-pressed={device.sfw} onclick={sfw}>SFW</button>
      <a href="#/settings/help" aria-label="Help" title="Help" onclick={shut}><Icon name="help" /></a>
    </div>
  </div>
  {#if tour.at >= 0}<Tour />{/if}
{/if}

<style>
  #bar .work-link { display: grid; place-items: center; flex: none; width: 40px; height: 40px; border-radius: calc(20px * var(--rs)); color: var(--dim); }
  #bar .work-link:hover, #bar .work-link[aria-current] { color: var(--ink); background: var(--up); }
  @media (max-width: 760px) { #bar .work-link { display: none; } }
</style>
