<script lang="ts">
  import { GENDERS, hidden, hide } from './lib/people'
  import { api, type Schemas } from './lib/api'
  import { ago } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { PAINTED } from './lib/paintings'
  import { BACKDROPS, CARDS, GROUPS, THEMES } from './lib/themes'
  import Backdrop from './Backdrop.svelte'
  import AdjustBackdrop from './AdjustBackdrop.svelte'
  import Icon from './Icon.svelte'
  import Libraries from './Libraries.svelte'
  import ConfigFile from './ConfigFile.svelte'
  import Log from './Log.svelte'
  import Speed from './Speed.svelte'
  import Metadata from './Metadata.svelte'
  import Fields from './Fields.svelte'
  import StashConnect from './StashConnect.svelte'
  import Storage from './Storage.svelte'
  import Work from './Work.svelte'
  import SharedThemes from './SharedThemes.svelte'
  import SignInDevice from './SignInDevice.svelte'
  import ThemeEditor from './ThemeEditor.svelte'
  import Plugins from './Plugins.svelte'
  import Moods from './Moods.svelte'
  import Profiles from './Profiles.svelte'
  import Tabs from './Tabs.svelte'
  import { allowed, findSettings, PARTS } from './lib/settings'
  import { phoneApp } from './lib/phone-app'
  import { learnPlugins, plugged } from './lib/plugged.svelte'
  import { onDestroy, tick, untrack } from 'svelte'
  import { startTour } from './ReviewTour.svelte'
  import { GUIDES, type Help } from './lib/guides'
  import { readHelp, startTour as startLook } from './lib/tour.svelte'
  // Shown only while a plugin that makes them is on, and only once if several do.
  const portraitMakers = $derived((app.me?.made_by ?? []).filter(m => m.kind === 'portrait-clip').slice(0, 1))
  const shown = $derived(PARTS.map(p => ({ name: p.name, sections: p.sections.filter(s => !s.unlisted && allowed(s, app.rights)) })).filter(p => p.sections.length)), here = $derived(app.path[1] || 'look')
  /** The tabs of System. Its other settings are under the first. */
  const tab = $derived(['config', 'log', 'speed'].includes(app.path[2]) ? app.path[2] : 'access')
  const lister = $derived(app.me?.made_by.find(m => m.kind === 'recommendations'))
  const typed = $derived(app.setting)
  let menu = $state<HTMLElement>(), body = $state<HTMLElement>()
  const hits = $derived(findSettings(typed, app.rights, plugged()))
  const asks = $derived(!!typed.trim())
  $effect(() => { if (asks) untrack(learnPlugins) })
  /** Goes to one setting: scrolls to its row, marks it and puts the focus on its control. Some pages ask the server first, so it waits for the row, until the person does something else. */
  function show(id: string) {
    const giveUp = new AbortController(), stop = () => giveUp.abort(), signal = giveUp.signal
    const look = () => {
      const row = body?.querySelector<HTMLElement>('#s-' + CSS.escape(id))
      if (!row) return
      stop()
      row.scrollIntoView({ block: row.offsetHeight > innerHeight * 0.6 ? 'start' : 'center' })
      const all = 'button:enabled,a[href],input:enabled,select:enabled', control = row.matches(all) ? row : row.querySelector<HTMLElement>('[data-main]:enabled') ?? row.querySelector<HTMLElement>('[aria-pressed=true]') ?? row.querySelector<HTMLElement>(all)
      control?.focus({ preventScroll: true })
      row.classList.remove('foundset'); void row.offsetWidth; row.classList.add('foundset')
      row.addEventListener('animationend', e => { if (e.target === row) row.classList.remove('foundset') })
    }
    const seen = new MutationObserver(look), late = setTimeout(stop, 10_000)
    signal.addEventListener('abort', () => { seen.disconnect(); clearTimeout(late) })
    for (const e of ['wheel', 'touchmove', 'pointerdown', 'keydown']) addEventListener(e, stop, { signal, passive: true })
    seen.observe(body!, { childList: true, subtree: true }); look()
    return stop
  }
  // The menu stays in sight while a page is scrolled, so another page starts at its top.
  let was = untrack(() => here)
  $effect(() => { if (here !== was) { was = here; if (app.path[1]) scrollTo(0, 0) } })
  $effect(() => { void here; const id = app.path[2]; if (id && !(here === 'system' && id === tab)) return untrack(() => show(id)) })
  /** On a phone the results take the place of the page they were typed on, until one is opened. */
  let typedAt = $state<string | null>(null)
  const finding = $derived(!!typed.trim() && typedAt === app.path.join('/'))
  const typing = (e: Event) => { if ((e.target as Element).id === 'q') typedAt = app.path.join('/') }
  async function again(id: string) { typedAt = null; await tick(); show(id) }
  onDestroy(() => (app.setting = ''))
  function searchKeys(e: KeyboardEvent) {
    const box = document.getElementById('q'), all = [...menu?.querySelectorAll<HTMLElement>('.hits a') ?? []], i = all.indexOf(e.target as HTMLElement)
    if (!typed.trim() || app.finding || (i < 0 && e.target !== box) || e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return
    if (e.key === 'Escape') { app.setting = ''; box?.focus() }
    else if (e.key === 'ArrowDown' && i < all.length - 1) all[i + 1].focus()
    else if (e.key === 'ArrowUp' && i >= 0) (i ? all[i - 1] : box)?.focus()
    else if (e.key === 'Enter' && i < 0) all[0]?.click()
    else return
    e.preventDefault()
  }
  let name = $state(app.me?.name ?? ''), old = $state(''), fresh = $state(''), note = $state(''), wrong = $state('')
  let sessions = $state<Schemas['Session'][]>([]), keys = $state<Schemas['Key'][]>([]), made = $state<Schemas['NewKey'] | null>(null), keyName = $state(''), scope = $state<Schemas['Scope']>('read')
  $effect(() => { note = wrong = ''; made = null; if (here === 'account' || here === 'api') read() })
  async function read() { try { if (here === 'account') sessions = await api.get('/sessions'); else if (here === 'api') keys = await api.get('/me/keys') } catch (e) { wrong = (e as Error).message } }
  async function save(f: () => Promise<unknown>, done = '') { wrong = note = ''; try { await f(); note = done } catch (e) { wrong = (e as Error).message } }
  const leave = () => save(async () => { await api.delete('/sessions/current'); location.hash = '#/scenes'; await app.enter() })

  /** A layout under the mouse or focus is shown in the preview, and on the page, until it leaves; nothing else on this page is a scene grid. */
  let peek = $state<string | null>(null)
  // The mouse counts only when it moves: focus can scroll a layout under one that rests.
  let mouse = { x: -1, y: -1 }
  // For the same reason, what the mouse leaves behind is the layout with focus, if one has it.
  // While looking through the layouts the preview never gets shorter: at the end of the page that would scroll the choices away under the mouse.
  let prevBox = $state<HTMLElement>(), hold = $state<number | null>(null)
  const look = (id: string | null) => { if (id && hold === null) hold = prevBox?.offsetHeight ?? null; if (!id) hold = null; peek = id }
  $effect(() => {
    const root = document.documentElement
    root.dataset.cards = peek ?? device.cards
    return () => { root.dataset.cards = localStorage.cards }
  })
  const SAMPLE = [{ studio: 'Harbour Films', date: '3 Dec', title: 'Afternoon light', who: 'Ada Birch', len: '34:12' }, { studio: 'North Window', date: '16 Oct', title: 'Balcony, July', who: 'Edda Frost', len: '21:40' }, { studio: 'Harbour Films', date: '2 Aug', title: 'Late island', who: 'Cleo Marsh', len: '46:05' }]
  const PAINT = ['linear-gradient(135deg,var(--accent),var(--accent2))', 'linear-gradient(160deg,var(--accent3),var(--accent))', 'linear-gradient(120deg,var(--accent2),var(--bg2) 90%)']
</script>
<!-- On the document, so that a key used here isn't taken by a remote control's arrows as well. -->
<svelte:document onkeydown={searchKeys} oninput={typing} onfocusin={typing} />
<svelte:window onpointermove={e => (mouse = { x: e.clientX, y: e.clientY })} />
{#snippet flip(id: string, label: string, help: string, on: boolean, set: (v: boolean) => void)}<div class="set1" id="s-{id}"><div><h3>{label}</h3>{#if help}<p>{help}</p>{/if}</div><button class="flip" role="switch" aria-checked={on} aria-label={label} onclick={() => set(!on)}><i></i></button></div>{/snippet}
{#snippet pick(id: string, label: string, opts: string[][], now: string, set: (v: string) => void, from?: Schemas['Maker'])}<div class="set1" id="s-{id}" class:tall={opts.length > 2} class:plugged={from}><div><h3>{label}{#if from}{#if app.me?.administrator}<a class="by" href="#/settings/plugins" title="Made by the {from.name} plugin"><Icon name="plug" />{from.name}</a>{:else}<small class="by" title="Made by the {from.name} plugin"><Icon name="plug" />{from.name}</small>{/if}{/if}</h3></div><div class="seg" role="group" aria-label={label}>{#each opts as [v, t] (v)}<button aria-pressed={v === now} onclick={() => set(v)}>{t}</button>{/each}</div></div>{/snippet}
{#snippet ofApp()}{@const newer = phoneApp?.newer?.()}{#if newer}<div class="set1" id="s-app-version"><div><h3>Version {newer} of this app is out</h3><p>Android asks before it is installed.</p></div><button class="do" onclick={() => phoneApp?.own()}>Update</button></div>{/if}<div class="set1" id="s-lock"><div><h3>Lock this app</h3><p>Only on this device. A code or a pattern, asked for whenever Alcova is opened.</p></div><button class="do" onclick={() => phoneApp?.own()}>Set up</button></div>
  <div class="set1" id="s-which-server"><div><h3>Server</h3><p>This app uses {location.host}.</p></div><button class="do" onclick={() => phoneApp?.own()}>Change</button></div>{/snippet}
<div class="settings" class:in={!!app.path[1]} class:finding>
  <div class="head">{#if app.path[1]}<a class="sback" href="#/settings" aria-label="All settings"><Icon name="back" /></a>{/if}<h1>Settings</h1></div>
  <nav class="snav" aria-label="Settings" bind:this={menu}>
    {#if typed.trim()}{#if hits.length}<div class="hits">{#each hits as h (h.key)}<a href={h.href} aria-current={h.key === app.path.slice(1).join('/') ? 'page' : undefined} onclick={() => { if (location.hash === h.href && app.path[2]) again(app.path[2]) }}><span>{h.name}<small>{h.under}</small></span></a>{/each}</div>{:else}<p class="none" role="status">Nothing found for “{typed.trim()}”.</p>{/if}
    {:else}{#each shown as p (p.name)}<div><h4>{p.name}</h4>{#each p.sections as s (s.id)}<a href="#/settings/{s.id}" aria-current={s.id === here ? 'page' : undefined}><Icon name={s.icon} /><span>{s.name}<small class="holds">{s.id === 'system' && phoneApp ? (app.me?.administrator ? 'Signing in, lock, config file, log, speed' : 'Lock and server') : s.about}</small></span></a>{/each}</div>{/each}{/if}<p class="about">Alcova {app.status?.version}<br /><a href="https://github.com/mrx-31415/alcova" target="_blank" rel="noreferrer noopener">Source code, free under the AGPL</a>{#if app.me?.administrator}<br /><a href="#/settings/review-tour">Review tour</a>{/if}</p></nav>
  <div class="sbody" bind:this={body}><section>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
    {#if here === 'look' && app.path[2] === 'themes'}<SharedThemes />
    {:else if here === 'look'}<h2>Look</h2><p class="scope">Only on this device</p><div class="sets">{@render pick('colours', 'Colours', [['dark', 'Dark'], ['light', 'Light'], ['auto', 'Like the device']], device.mode, v => device.set('mode', v))}<div class="set1 tall" id="s-theme"><div><h3>Theme</h3><p>Colours, and a little of the shape.</p></div><div class="tpick"><ThemeEditor />{#each GROUPS as g (g)}<h4 class="tgroup">{g}</h4><div class="themes">{#each THEMES.filter(t => t.group === g) as t (t.id)}<button class="theme1" data-theme={t.id} data-mode={device.dark ? 'dark' : 'light'} aria-pressed={device.theme === t.id} onclick={() => device.set('theme', t.id)}><span class="dots" aria-hidden="true"><i></i><i></i><i></i></span><b>{t.name}</b><small>{t.hint}</small></button>{/each}</div>{/each}</div></div><div class="set1 tall" id="s-backdrop"><div><h3>Backdrop</h3><p>What is drawn behind the page: a painting, or a drawing in the theme's colours.</p></div><div class="lpick" role="group" aria-label="Backdrop">{#each BACKDROPS as b (b.id)}{#if b.id === PAINTED[0]}<h4>Paintings</h4>{:else if b.id === 'aurora'}<h4>Drawn in the theme's colours</h4>{/if}<button class="lay1" aria-pressed={device.backdrop === b.id} onclick={() => device.set('backdrop', b.id)}><Backdrop kind={b.id} tune={device.behind === b.id ? device.tune : undefined} small />{b.name}</button>{/each}</div><AdjustBackdrop kind={device.behind} tune={device.tune} set={t => device.adjust(device.behind, t)} /></div><div class="set1 tall" id="s-cards"><div><h3>Cards</h3><p>How scenes are laid out in lists, whatever the theme.</p></div><div class="lpick" role="group" aria-label="Cards" onpointerleave={() => look(document.activeElement?.closest<HTMLElement>('[data-lay]')?.dataset.lay ?? null)}>{#each CARDS as c (c.id)}<button class="lay1" data-lay={c.id} aria-pressed={device.cards === c.id} onclick={() => device.set('cards', c.id)} onpointermove={e => { if ((e.clientX !== mouse.x || e.clientY !== mouse.y) && peek !== c.id) look(c.id) }} onfocus={() => look(c.id)} onblur={() => look(null)}><span class="draw" aria-hidden="true"><i></i><i></i><i></i></span>{c.name}</button>{/each}</div><div class="lprev" aria-hidden="true" bind:this={prevBox} style:min-height={hold === null ? null : `${hold}px`}><div class="grid">{#each SAMPLE as x, i (x.title)}<article class="card"><span class="cover"><span class="pic" style:background={PAINT[i]}><span class="len">{x.len}</span></span></span><div class="text"><p class="from"><span class="st">{x.studio}</span><time>{x.date}</time></p><h3>{x.title}</h3><p class="who">{x.who}</p></div><div class="frames">{#each { length: 6 } as _, n (n)}<i style:background={PAINT[(i + n) % 3]}></i>{/each}</div><div class="cells"><span class="c-title">{x.title}</span><span class="c-who">{x.who}</span><span class="c-num">{x.len}</span></div></article>{/each}</div></div></div>{@render pick('size', 'Size', [['small', 'Small'], ['medium', 'Medium'], ['large', 'Large']], device.size, v => device.set('size', v))}</div>
    {:else if here === 'playback'}<h2>Playback</h2><p class="scope">Only on this device</p><div class="sets">{@render flip('previews', 'Enable scene previews', '', device.previews, v => device.set('previews', v))}{@render flip('autoplay', 'Play scenes automatically', '', device.autoplay, v => device.set('autoplay', v))}{#each portraitMakers as m (m.plugin)}{@render pick('portraits', 'Moving portraits', [['always', 'Always'], ['hover', 'On hover or focus'], ['never', 'Never']], device.portraits, v => device.set('portraits', v), m)}{/each}</div>
    {:else if here === 'sfw'}<h2>SFW mode</h2><p class="scope">Only on this device</p><div class="sets">{@render flip('sfw', 'SFW mode', 'Covers pictures and turns the sound off. Alt and S does the same anywhere.', device.sfw, v => device.set('sfw', v))}{@render pick('pictures', 'Pictures', [['blur', 'Blurred'], ['hide', 'Hidden']], device.sfwPics, v => device.set('sfwPics', v))}{@render flip('words', 'Cover titles and names too', '', device.sfwWords, v => device.set('sfwWords', v))}{@render flip('peek', 'Show what the mouse is on', '', device.sfwPeek, v => device.set('sfwPeek', v))}{@render flip('start', 'Start in SFW mode', 'Each new tab opens covered.', device.sfwStart, v => device.set('sfwStart', v))}</div>
    {:else if here === 'review-tour' && app.me?.administrator}
      <h2>Review tour</h2>
      <p class="mock">Walk through the main screens and check how browsing, playback and settings behave.</p>
      <button class="do main" onclick={() => startTour()}>Start tour</button>
    {:else if here === 'taste'}<h2>Taste</h2><p class="scope">On all your devices</p>
      <div class="sets"><div class="set1 tall" id="s-genders"><div><h3>Show performers who are</h3><p>For the list of performers. Those whose gender isn't known are always shown.</p></div>
      <div class="genders">{#each GENDERS as [g, t] (g)}<label class="tick"><input type="checkbox" checked={!hidden().includes(g)} onchange={e => hide(g, !e.currentTarget.checked)} />{t}</label>{/each}</div></div>
        {#if lister}<div class="set1" id="s-lists"><div><h3>Lists for you</h3><p>{lister.name} makes them from what you watched, rated and marked as a favourite. You turn them on and off on their page.</p></div><a class="do" href="#/for-you" style="display:grid;place-items:center">Open</a></div>{/if}</div>
    {:else if here === 'moods'}<Moods />
    {:else if here === 'profiles'}<Profiles />
    {:else if here === 'account'}<h2>Account</h2><p class="scope">On all your devices</p>
      <form class="sets" onsubmit={e => { e.preventDefault(); save(async () => { await api.patch('/me', { name }); if (app.me) app.me.name = name }, 'Name saved') }}><div class="set1 tall" id="s-name"><div><h3>Name</h3></div><label class="fld"><input aria-label="Name" bind:value={name} required maxlength="60" /></label><button class="do add">Save name</button></div></form><br />
      <form class="sets" onsubmit={e => { e.preventDefault(); save(async () => { await api.patch('/me', { password: fresh, old_password: old || null }); old = fresh = ''; if (app.me) app.me.has_password = true }, 'Password saved. Your other devices have to sign in again') }}><div class="set1 tall" id="s-password"><div><h3>{app.me?.has_password ? 'Change password' : 'Choose a password'}</h3></div>
        {#if app.me?.has_password}<label class="fld"><input type="password" placeholder="Old password" aria-label="Old password" autocomplete="current-password" bind:value={old} required /></label>{/if}
        <label class="fld"><input type="password" placeholder="New password" aria-label="New password" autocomplete="new-password" bind:value={fresh} required minlength="8" /></label><button class="do add">Save password</button></div></form>
      <br /><div class="sets"><div class="set1 tall" id="s-devices"><div><h3>Signed-in devices</h3></div><div class="lines">{#each sessions as s (s.id)}<div><span><b>{s.device}</b><small>{s.current ? 'This one' : 'Used ' + ago(s.used_at)}</small></span>{#if !s.current}<button class="do" onclick={() => save(async () => { await api.delete('/sessions/' + s.id); await read() })}>Sign out</button>{/if}</div>{:else}<p>Nobody has to sign in here, so there is nothing to list.</p>{/each}</div></div><SignInDevice done={read} /></div>
      {#if app.status?.sign_in}<br /><button class="do danger" id="s-sign-out" onclick={leave}>Sign out</button>{/if}
    {:else if here === 'help'}<h2>Help</h2>
      <div class="sets"><div class="set1" id="s-tour"><div><h3>Quick tour</h3><p>Shows where things are, in less than a minute.</p></div><button class="do" onclick={() => startLook()}>Start the tour</button></div></div>
      <br /><div class="sets"><div class="set1 tall" id="s-pages"><div><h3>How pages work</h3><p>Each opens the page it is about and points things out there.</p></div><div class="lines">{#each Object.entries(GUIDES).filter(([, g]) => (!g.edits || app.me?.can_edit) && (!g.runs || app.me?.administrator)) as [k, g] (k)}<div><span><b>{g.name}</b><small>{g.about}</small></span><button class="do" style:flex="none" aria-label="Show me: {g.name}" onclick={() => readHelp(k as Help)}>Show me</button></div>{/each}</div></div></div>
      <br /><div class="sets"><div class="set1" id="s-guide"><div><h3>The guide</h3><p>How to do things in Alcova, step by step.</p></div><a class="do" href="https://github.com/mrx-31415/alcova/blob/main/docs/guide.md" target="_blank" rel="noreferrer noopener">Read it</a></div>
      <div class="set1" id="s-report"><div><h3>Report a problem or ask for something</h3><p>On GitHub, where anyone can read it, so leave out names and pictures from your library. This is Alcova {app.status?.version}.</p></div><a class="do" href="https://github.com/mrx-31415/alcova/issues" target="_blank" rel="noreferrer noopener">Open GitHub</a></div></div>
    {:else if here === 'api'}<h2>API</h2><p class="scope">On all your devices</p>
      {#if made}<div class="newkey"><b>Copy this key now. It isn't shown again.</b><code>{made.key}</code></div>{/if}
      <div class="sets"><div class="set1 tall" id="s-keys"><div><h3>API keys</h3><p>For scripts and other apps.</p></div><div class="lines">{#each keys as k (k.id)}<div><span><b>{k.name}</b><small>{{ read: 'Can look, not change', edit: 'Can change the library', admin: 'Can do everything you can' }[k.scope]} · {k.used_at ? 'used ' + ago(k.used_at) : 'never used'}</small></span><button class="do" onclick={() => save(async () => { await api.delete('/me/keys/' + k.id); await read() })}>Remove</button></div>{:else}<p>No keys yet.</p>{/each}</div>
        <form class="mkkey" onsubmit={e => { e.preventDefault(); save(async () => { made = await api.post('/me/keys', { name: keyName, scope }); keyName = ''; await read() }) }}><input aria-label="Name of the key" placeholder="What is it for?" bind:value={keyName} required maxlength="60" /><select aria-label="What it may do" bind:value={scope}><option value="read">Can look</option><option value="edit">Can change the library</option><option value="admin">Can do everything</option></select><button class="do">Make key</button></form></div></div><br />
      <div class="sets"><div class="set1" id="s-explorer"><div><h3>API explorer</h3><p>Every request Alcova understands, with examples you can run on your own library.</p></div><a class="do" href="/api" target="_blank" style="display:grid;place-items:center">Open</a></div></div>
    {:else if here === 'libraries' && app.me?.administrator}<Libraries />
    {:else if here === 'stash' && app.me?.administrator}<StashConnect />
    {:else if here === 'metadata' && app.me?.administrator}<Metadata />
    {:else if here === 'fields' && app.me?.administrator}<Fields />
    {:else if here === 'work' && app.me?.administrator}<Work />
    {:else if here === 'storage' && app.me?.administrator}<Storage />
    {:else if here === 'plugins' && app.me?.administrator}<Plugins />
    {:else if here === 'system' && app.me?.administrator}<h2>System</h2><p class="scope">For everyone on this server</p>
      <Tabs tabs={[{ key: 'access', name: 'Signing in' }, { key: 'config', name: 'Config file' }, { key: 'log', name: 'Log' }, { key: 'speed', name: 'Speed' }]} at={tab} go={k => (location.hash = '#/settings/system' + (k === 'access' ? '' : '/' + k))} label="System" />
      <div class="stab" id="part-{tab}" role="tabpanel" aria-labelledby="tab-{tab}">{#if tab === 'config'}<ConfigFile />{:else if tab === 'log'}<Log />{:else if tab === 'speed'}<Speed />{:else}<div class="sets">{@render flip('ask', 'Ask for a password', 'Without it, everyone who can reach this server uses it as you. Only possible with one person.', !!app.status?.sign_in, v => save(async () => { await api.put('/server/sign-in', { required: v }); await app.enter() }))}{#if phoneApp}{@render ofApp()}{/if}</div>{/if}</div>
    {:else if here === 'system' && phoneApp}<h2>System</h2><p class="scope">Only on this device</p><div class="sets">{@render ofApp()}</div>{/if}
  </section></div>
</div>
