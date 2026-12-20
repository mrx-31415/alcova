<script lang="ts">
  import { tick } from 'svelte'
  import PeoplePanel from './PeoplePanel.svelte'
  import { picked } from './lib/people.svelte'
  import { picked as tagsPicked } from './lib/tags.svelte'
  import Performer from './Performer.svelte'
  import Moments from './Moments.svelte'
  import Performers from './Performers.svelte'
  import Tag from './Tag.svelte'
  import Tags from './Tags.svelte'
  import TagsPanel from './TagsPanel.svelte'
  import Tidy from './Tidy.svelte'
  import Changes from './Changes.svelte'
  import { chosen, parts } from './lib/filter'
  import { app, device } from './lib/state.svelte'
  import Door from './Door.svelte'
  import Find from './Find.svelte'
  import Icon from './Icon.svelte'
  import Logo from './Logo.svelte'
  import New from './New.svelte'
  import Panel from './Panel.svelte'
  import Scene from './Scene.svelte'
  import Scenes from './Scenes.svelte'
  import Settings from './Settings.svelte'
  const review = [
    ['scenes', 'Browse scenes', 'Open Filter, apply one condition and clear it. Change Sort and reverse its direction.'],
    ['scenes', 'Open a scene', 'Pick any playable scene and use Play. Go back to check whether the list keeps your place. If the library is empty, choose Next.'],
    ['moments', 'Find a moment', 'Try filtering Moments. If one is available, open it and check that its scene starts at the marked time.'],
    ['performers', 'Find a performer', 'Search for a performer and open their page to see the scenes linked to them.'],
    ['tags', 'Browse the tag tree', 'Expand and collapse a tag group. Open a tag to see where it is used.'],
    ['settings/look', 'Check settings', 'Check that device settings fit the screen and that you can get back to the full settings list.'],
  ]
  let reviewStep = $state(-1), reviewHeading = $state<HTMLHeadingElement>()
  async function showReview(step: number) {
    reviewStep = step
    app.panel = false
    location.hash = step < 0 ? '#/settings/review-tour' : '#/' + review[step][0]
    await tick()
    if (step >= 0) reviewHeading?.focus()
  }
  const root = document.documentElement
  let total = $state<number | null>(null), q = $state(app.view.q), wait = 0
  // The filters of the list shown; elsewhere the scenes' own, which Filter opens.
  const listed = $derived(app.page === 'performers' ? 'performers' : app.page === 'tags' && !app.path[1] ? 'tags' : 'scenes')
  const n = $derived(listed === 'tags' ? tagsPicked() : listed === 'performers' ? picked() : chosen(app.view).reduce((n, s) => n + parts(s).length, 0)), inside = $derived(!!app.me)
  let peopleTotal = $state<number | null>(null), momentsTotal = $state<number | null>(null), tagsTotal = $state<number | null>(null)
  function filter() { if (app.page === 'tag' || (app.page === 'tags' && app.path[1])) { addEventListener('hashchange', () => (app.panel = true), { once: true }); location.hash = '#/tags'; return } if (listed !== 'scenes' || app.page === 'scenes' || app.page === 'moments') app.panel = !app.panel; else { addEventListener('hashchange', () => (app.panel = true), { once: true }); location.hash = '#/scenes' } }
  app.enter()
  history.scrollRestoration = 'manual'
  $effect(() => { root.dataset.page = app.page === 'tags' && app.path[1] ? 'tidy' : app.page; root.classList.toggle('open', app.panel && (app.page === 'scenes' || app.page === 'moments' || listed !== 'scenes')) })
  $effect(() => { q = app.view.q })
  const type = () => { clearTimeout(wait); wait = window.setTimeout(() => { if (app.page === 'scenes' || app.page === 'moments') { app.view.q = q.trim(); app.changed() } else app.words(q.trim()) }, 160) }
  const sfw = () => device.set('sfw', !device.sfw)
  // The list stays behind the other pages, and comes back where it was.
  let y = 0
  const list = (_: HTMLElement) => { const f = () => { if (app.page === 'scenes') y = scrollY }; addEventListener('scroll', f, { passive: true }); return { destroy: () => removeEventListener('scroll', f) } }
  let last = app.page
  $effect.pre(() => { if (app.page !== last && last === 'scenes') y = scrollY })
  $effect(() => { const p = app.page; if (p !== last) { last = p; scrollTo(0, p === 'scenes' ? y : 0) } })
  function keys(e: KeyboardEvent) {
    if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === 'KeyS') { e.preventDefault(); sfw(); return }
    if (!inside || app.finding) return
    if ((e.ctrlKey || e.metaKey) && e.key === 'k') { e.preventDefault(); app.finding = true }
    else if (e.key === 'Escape' && !(e.target as Element)?.closest?.('.saved:has([aria-expanded=true])')) app.panel = false
    else if (e.key === '/' && !/INPUT|SELECT|TEXTAREA/.test(document.activeElement?.tagName ?? '')) { e.preventDefault(); document.getElementById('q')?.focus() }
  }
  // The player has its own button for this.
  $effect(() => { addEventListener('sfw', sfw); return () => removeEventListener('sfw', sfw) })
  const working = $derived(app.me?.administrator && !!app.jobs?.running.length)
  const shut = () => document.getElementById('menu')?.hidePopover()
</script>
<svelte:window onkeydowncapture={keys} />
{#snippet workLink(label: boolean)}
  <a class="work-link" href="#/settings/work" aria-label="Background work is running" title="Background work is running" aria-current={app.page === 'settings' && app.path[1] === 'work' ? 'page' : undefined}><Icon name="work" />{#if label}Work{/if}</a>
{/snippet}
{#if !inside}{#if app.status || app.trouble}<Door />{/if}
{:else}
  <header id="bar">
    <a class="logo" href="#/scenes" aria-label="Alcova, scenes"><Logo /></a>
    <nav class="pages"><a href="#/scenes" aria-current={app.page === 'scenes' ? 'page' : undefined}><Icon name="scenes" /><span>Scenes</span></a><a href="#/performers" aria-current={app.page === 'performers' || app.page === 'performer' ? 'page' : undefined}><Icon name="people" /><span>Performers</span></a><a class="wide1" href="#/moments" aria-current={app.page === 'moments' ? 'page' : undefined}><Icon name="marker" /><span>Moments</span></a><a class="wide1" href="#/tags" aria-current={app.page === 'tags' || app.page === 'tag' ? 'page' : undefined}><Icon name="tag" /><span>Tags</span></a>{#if app.me?.can_edit && app.fresh}<a href="#/new" aria-current={app.page === 'new' ? 'page' : undefined}><Icon name="new" /><span>New</span><i class="newn">{app.fresh > 99 ? '99+' : app.fresh}</i></a>{/if}<button popovertarget="menu" class="menub"><span>More</span></button></nav>
    <button id="all" class="icon" aria-label="Search everything" title="Search everything (Ctrl K)" onclick={() => (app.finding = true)}><Icon name="search" /><span>Search everything</span></button>
    <label class="search"><Icon name="search" /><input id="q" type="search" placeholder={app.page === "moments" ? "Search moments" : "Search scenes"} aria-label={app.page === "moments" ? "Search moments" : "Search scenes"} autocomplete="off" bind:value={q} oninput={type} /></label>
    <button class="icon sfwb" aria-label="SFW mode" title="SFW mode (Alt S)" aria-pressed={device.sfw} onclick={sfw}><Icon name={device.sfw ? 'hide' : 'show'} /></button>
    {#if working}{@render workLink(false)}{/if}
    <button id="filter" class="icon" aria-expanded={app.panel} aria-controls="side" onclick={filter}><Icon name="filter" /><span>Filter</span>{#if n}<i id="count">{n}</i>{/if}</button>
  </header>
  <div id="frame">
    <aside id="side" aria-label="Filters" hidden={app.page !== 'scenes' && app.page !== 'moments' && listed === 'scenes'}>{#if app.page === 'performers'}<PeoplePanel total={peopleTotal} />{:else if listed === 'tags'}<TagsPanel total={tagsTotal} />{:else if app.page === 'moments'}<Panel total={momentsTotal} />{:else}<Panel {total} />{/if}</aside>
    <main id="main">
      {#if reviewStep >= 0}
        <section class="review-tour" aria-label="Review tour">
          <small>Review tour · {reviewStep + 1} of {review.length}</small>
          <h2 tabindex="-1" bind:this={reviewHeading}>{review[reviewStep][1]}</h2>
          <p>{review[reviewStep][2]}</p>
          <div class="review-actions">
            <button class="do" onclick={() => showReview(-1)}>Exit tour</button>
            <button class="do" disabled={reviewStep === 0} onclick={() => showReview(reviewStep - 1)}>Back</button>
            {#if reviewStep + 1 < review.length}
              <button class="do main" onclick={() => showReview(reviewStep + 1)}>Next</button>
            {:else}
              <button class="do main" onclick={() => showReview(-1)}>Finish</button>
            {/if}
          </div>
        </section>
      {/if}
      <div use:list hidden={app.page !== 'scenes'}><Scenes bind:total /></div>
      {#if app.page === 'scene'}<Scene id={+app.path[1]} />{:else if app.page === 'performers'}<Performers bind:total={peopleTotal} />{:else if app.page === 'performer'}{#key app.path[1]}<Performer id={+app.path[1]} />{/key}{:else if app.page === 'new' && app.me?.can_edit}<New />{:else if app.page === 'changes' && app.me?.can_edit}<Changes />{:else if app.page === 'moments'}<Moments bind:total={momentsTotal} />{:else if app.page === 'tags' && app.path[1] === 'tidy' && app.me?.can_edit}<Tidy />{:else if app.page === 'tags'}<Tags bind:total={tagsTotal} />{:else if app.page === 'tag'}{#key app.path[1]}<Tag id={+app.path[1]} />{/key}{:else if app.page === 'settings'}<Settings startTour={() => showReview(0)} />{/if}
    </main>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div id="veil" onclick={() => (app.panel = false)}></div>
  <nav id="dock">
    <a href="#/scenes" aria-current={app.page === 'scenes' ? 'page' : undefined}><Icon name="scenes" />Scenes</a>
    <a href="#/performers" aria-current={app.page === 'performers' || app.page === 'performer' ? 'page' : undefined}><Icon name="people" />Performers</a>
    <button onclick={() => (app.finding = true)}><Icon name="search" />Search</button>
    <button id="dfilter" onclick={filter}><Icon name="filter" />Filter{#if n}<i id="dcount">{n}</i>{/if}</button>
    {#if working}{@render workLink(true)}{/if}
    <button popovertarget="menu"><Icon name="menu" />Menu{#if app.me?.can_edit && app.fresh}<i class="newn dot" aria-label="{app.fresh} new"></i>{/if}</button>
  </nav>
  {#if app.finding}<Find />{/if}
  <div id="menu" popover>
    {#if app.me?.can_edit}<a href="#/new" onclick={shut}><Icon name="new" /><span>New scenes</span>{#if app.fresh}<i class="newn">{app.fresh > 99 ? '99+' : app.fresh}</i>{/if}</a>{/if}
    <button class="sfwb" aria-pressed={device.sfw} onclick={() => { sfw(); shut() }}><Icon name={device.sfw ? 'hide' : 'show'} /><span>SFW mode</span></button>
    <button id="mode" onclick={() => device.set('mode', device.dark ? 'light' : 'dark')}><Icon name="mode" /><span>{device.dark ? 'Light' : 'Dark'} colours</span></button>
    <a class="narrow1" href="#/moments" onclick={shut}><Icon name="marker" /><span>Moments</span></a>
    <a class="narrow1" href="#/tags" onclick={shut}><Icon name="tag" /><span>Tags</span></a>
    {#if app.me?.can_edit}<a href="#/changes" onclick={shut}><Icon name="check" /><span>Changes</span></a>{/if}
    <a href="#/settings" onclick={shut}><Icon name="gear" /><span>Settings</span></a>
  </div>
{/if}

<style>
  #bar .work-link { display: grid; place-items: center; flex: none; width: 40px; height: 40px; border-radius: 20px; color: var(--dim); }
  #bar .work-link:hover, #bar .work-link[aria-current] { color: var(--ink); background: var(--up); }
  @media (max-width: 760px) { #bar .work-link { display: none; } }
  .review-tour { margin: 0 0 16px; padding: 14px; background: var(--bg2); border: 1px solid var(--line); border-radius: var(--r); }
  .review-tour small { color: var(--dim); }
  .review-tour h2 { margin: 2px 0; }
  .review-tour p { margin: 4px 0 10px; }
  .review-actions { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }
</style>
