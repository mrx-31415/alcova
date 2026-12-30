<script lang="ts">
  import { troubles } from './lib/tree'
  import { tick, untrack } from 'svelte'
  import { linear } from 'svelte/easing'
  import { Tween } from 'svelte/motion'
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, num } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { THEMES } from './lib/themes'
  import concert from './covers/concert.webp'
  import Folders from './Folders.svelte'
  import Icon from './Icon.svelte'
  import Logo from './Logo.svelte'
  import SetupArch from './SetupArch.svelte'
  import SetupKeys from './SetupKeys.svelte'
  import SetupPlugins from './SetupPlugins.svelte'
  import StashPictures from './StashPictures.svelte'
  import StashReport from './StashReport.svelte'
  import { local } from './lib/machines'
  import { inWords, takes } from './lib/plugins'
  import { drawn, qr } from './lib/qr'
  import { startTour } from './lib/tour.svelte'
  import { PHASES, WAYS, far, reach, type Then } from './lib/stash'
  /** The first minutes on a new server, a step at a time. The server keeps how far it is, so this can be left and opened again. */
  type Step = Schemas['SetupStep']
  const STEPS: [Step | 'account', string][] = [['account', 'Account'], ['library', 'Library'], ['arrivals', 'New videos'], ['details', 'Details'], ['files', 'Files'], ['plugins', 'Plugins'], ['look', 'Look'], ['ready', 'Ready']]
  const place = (s: Step | null | undefined) => Math.max(0, STEPS.findIndex(x => x[0] === s))
  let at = $state(untrack(() => place(app.me?.setup))), wrong = $state(''), busy = $state(false), box = $state<HTMLElement>(), arch = $state<HTMLElement>()
  const step = $derived(STEPS[at][0])
  // Pages of a step. Coming back starts at its first one, which asks nothing twice.
  let page = $state('')

  const PLUGINS = STEPS.findIndex(s => s[0] === 'plugins')

  // The account
  let name = $state(''), password = $state(''), open = $state(false)
  async function begin(e: Event) {
    e.preventDefault()
    await doing(async () => {
      await api.post('/setup', { code: app.path[1], name, password: open ? null : password, guided: true })
      password = ''; app.setting_up = true
      try { await app.enter(); history.replaceState(null, '', '#/scenes'); app.read() } finally { app.setting_up = false }
      if (app.me?.setup) { await read(); go(place(app.me.setup)) }
    })
  }

  // Stash: connect, see what was found, and choose what happens afterwards. Then it is copied while the setup goes on.
  let stash = $state.raw<Schemas['StashConnection'] | null>(null), found = $state.raw<Schemas['StashPreview'] | null>(null), mine = $state<Schemas['FolderCheck'][]>([])
  let address = $state(''), key = $state(''), browsing = $state(false), blobs = $state<string | null>(null), generated = $state<string | null>(null), own = $state(false), seeking = $state(false), pointing = $state(-1), way = $state<Then>('follow'), now = $state(Date.now())
  const copy = $derived(stash?.copy), copying = $derived(copy?.state === 'running' || copy?.state === 'waiting'), copied = $derived(!!stash?.copied), coming = $derived(copying || copied || copy?.state === 'failed')
  const inStash = $derived(found?.counts.find(c => c.what === 'Scenes')?.count ?? 0), wrongs = $derived(mine.filter(f => f.copy && f.tried && f.found * 10 < f.tried * 9))
  const chosen = $derived(WAYS.find(w => w.id === (stash?.then ?? (stash?.left ? 'move' : way)))!)
  /** Where Stash is said: its address, or only its database file. */
  const from = $derived(stash?.database && !stash.address ? 'file' : 'connect')
  /** What each page of the Stash steps goes back to. */
  const BEFORE: Record<string, string> = $derived({ connect: '', file: 'connect', found: from, after: 'coming', coming: '' })

  // What the server has now
  let set = $state<Schemas['Settings'] | null>(null), libraries = $state<Schemas['Library'][]>([]), storage = $state<Schemas['Storage'] | null>(null), moments = $state(0)
  const folders = $derived(libraries.flatMap(l => l.folders)), there = $derived(libraries.reduce((n, l) => n + l.scenes, 0))
  const scan = $derived(app.jobs?.running.find(r => r.kind === 'scan')), scans = $derived(!!scan || !!app.jobs?.waiting.some(w => w.kind === 'scan' && w.count))
  const reads = $derived(app.jobs?.waiting.find(w => w.kind === 'read')), left = $derived((reads?.count ?? 0) + (app.jobs?.running.filter(r => r.kind === 'read').length ?? 0))
  const videos = $derived(there + left || (copying ? inStash : 0))
  async function read() {
    try { [set, stash, libraries, storage] = await Promise.all([api.get<Schemas['Settings']>('/settings'), api.get<Schemas['StashConnection']>('/stash'), api.get<Schemas['Library'][]>('/libraries'), api.get<Schemas['Storage']>('/folders')]) } catch (e) { wrong = (e as Error).message }
    if (there) moments = (await api.post<Schemas['MomentPage']>('/moments/query', { limit: 1 }).catch(() => null))?.total ?? 0
  }
  const again = async () => { if (stash) await readStash(); try { [libraries, storage] = await Promise.all([api.get<Schemas['Library'][]>('/libraries'), api.get<Schemas['Storage']>('/folders')]) } catch { /* the next change asks again */ } }
  $effect(() => { if (app.me) untrack(read) })
  // Work reports many times a second, and what is shown of it needs no more than one look a second.
  let soon = 0
  $effect(() => { void app.work; void app.revision; if (app.me) soon ||= window.setTimeout(() => { soon = 0; again() }, 900) })
  $effect(() => () => clearTimeout(soon))

  async function doing(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } busy = false }
  const change = (c: Partial<Schemas['Settings']>) => doing(async () => { set = await api.change<Schemas['Settings']>('/settings', c) })
  async function go(to: number, sub = '') { at = to; page = sub; wrong = ''; removing = 0; await tick(); scrollTo(0, 0); box?.querySelector('h1')?.focus({ preventScroll: true }) }
  /** The next step. The server is told only of steps nobody was at before. */
  const on = () => doing(async () => {
    const to = STEPS[at + 1][0] as Step
    if (at + 1 > place(app.me?.setup)) { await api.put('/server/setup', { step: to }); if (app.me) app.me.setup = to }
    await go(at + 1)
  })
  /** Ends it, and the arch opens into the library. */
  async function done(to = '#/scenes') {
    await doing(async () => {
      await api.put('/server/setup', { step: null })
      const show = async () => {
        location.hash = to; if (app.me) app.me.setup = null
        await tick()
        for (const end = performance.now() + 600; performance.now() < end && !document.querySelector('#main .card img, #main .empty');) await new Promise(r => setTimeout(r, 30))
      }
      const r = arch?.getBoundingClientRect(), root = document.documentElement
      if (!r || to !== '#/scenes' || !document.startViewTransition || matchMedia('(prefers-reduced-motion: reduce)').matches) { await show(); if (to === '#/scenes') startTour(0); return }
      root.style.setProperty('--arch', `${Math.max(0, r.top)}px ${Math.max(0, innerWidth - r.right)}px ${Math.max(0, innerHeight - r.bottom)}px ${Math.max(0, r.left)}px`)
      root.classList.add('arch-opens')
      const t = document.startViewTransition(show)
      t.finished.finally(() => { root.classList.remove('arch-opens'); root.style.removeProperty('--arch'); startTour(0) })
      await t.updateCallbackDone
    })
  }

  // Folders
  let adding = $state(false), removing = $state(0)
  const picks = $derived(step === 'library' && !(page in BEFORE && page) && (page === 'folders' || !!folders.length && !coming))
  async function add(path: string) {
    const id = libraries[0]?.id ?? (await api.post<Schemas['MadeId']>('/libraries', { name: 'Videos' })).id
    await api.post(`/libraries/${id}/folders`, { path }); adding = false; tried = null; late = false; of = ''; await again(); app.refreshJobs()
  }
  const remove = (f: Schemas['Folder']) => { if (f.scenes && removing !== f.id) { removing = f.id; return } removing = 0; doing(async () => { await api.delete('/folders/' + f.id); tried = null; late = false; of = ''; await again() }) }

  async function readStash() { try { stash = await api.get<Schemas['StashConnection']>('/stash') } catch { /* the next change asks again */ } }
  $effect(() => { if (!copying) return; const t = setInterval(() => (now = Date.now()), 1000); return () => clearInterval(t) })
  const known = async () => { await readStash(); address = stash?.address ?? ''; way = stash?.then ?? (stash?.left ? 'move' : way) }
  async function toStash() { await known(); if (coming) return go(at, 'coming'); if (from === 'file') return toFile(); go(at, 'connect'); if (!address) look(false) }
  // Or its database file, for when it doesn't run any more. Where it usually is, Alcova finds it.
  let kept = $state.raw<Schemas['StashFile'][] | null>(null)
  async function toFile() { browsing = false; go(at, 'file'); if (kept) return; try { kept = await api.post<Schemas['StashFile'][]>('/stash/files', {}) } catch { kept = [] } }
  // A Stash nearby, so its address needn't be known. The network around it is only looked through when asked.
  let near = $state.raw<Schemas['StashFound'][] | null>(null), looking = $state<'' | 'near' | 'network'>('')
  async function look(network: boolean) {
    looking = network ? 'network' : 'near'
    try { near = await api.post<Schemas['StashFound'][]>('/stash/find', { network }); if (near.length === 1 && !address) address = near[0].address } catch (e) { if (network) wrong = (e as Error).message }
    looking = ''
  }
  // What was found is read and checked while someone still looks at it. Another choice starts that again.
  const leave = $derived(found?.plugin_tags.map(p => `managed by: ${p.plugin}`.toLowerCase()) ?? []), places = $derived(mine.map(({ stash, here, copy }) => ({ stash, here, copy })))
  const sure = $derived(page === 'found' && !!found && !coming && !busy && !seeking && pointing < 0 && !wrongs.length && mine.some(f => f.copy))
  const ahead = $derived(sure ? JSON.stringify({ folders: places, leave, pictures: blobs }) : '')
  $effect(() => { const b = ahead; if (!b) return; const t = setTimeout(() => api.post('/stash/read', JSON.parse(b)).catch(() => { /* the copy says what is wrong */ }), 600); return () => clearTimeout(t) })
  const check = async () => { found = await api.post<Schemas['StashPreview']>('/stash/preview', { folders: mine.map(({ stash, here, copy }) => ({ stash, here, copy })) }); mine = found.folders.map(f => ({ ...f })) }
  async function see(at1: { address?: string; key?: string; database?: string }) {
    stash = await api.put<Schemas['StashConnection']>('/stash', at1)
    key = ''; found = await api.post<Schemas['StashPreview']>('/stash/preview', {}); mine = found.folders.map(f => ({ ...f }))
    await go(at, 'found')
  }
  const connect = (e: Event) => { e.preventDefault(); doing(() => see({ address: address.trim(), key: key || undefined })) }
  /** Whoever has only the file left is done with Stash, most likely. */
  const open1 = async (database: string) => { await see({ database }); if (!stash?.then) way = 'move' }
  const bring = () => doing(async () => {
    stash = await api.post<Schemas['StashConnection']>('/stash/copy', { folders: places, library: 'Videos', leave, pictures: blobs, generated, own_pictures: own, then: stash?.then, every_minutes: 60 })
    await go(at, 'after')
  })
  const after = () => doing(async () => {
    stash = await api.put<Schemas['StashConnection']>('/stash/then', { then: way, every_minutes: 60 })
    const to = STEPS[at + 1][0] as Step
    if (at + 1 > place(app.me?.setup)) { await api.put('/server/setup', { step: to }); if (app.me) app.me.setup = to }
    await go(at + 1)
  })
  const drop = () => doing(async () => { await api.delete('/stash/copy'); await known(); await go(at, from) })

  // How long it takes to go through every video, so it is known before choosing how often. With Stash it is tried while
  // someone looks at what was found, as nothing can be looked for during the copy. Only roughly, as it depends
  // on what the disk still remembers. Trying again would be quicker than it really is, so the first answer stays.
  type Tried = Schemas['TriedScan']
  let tried = $state.raw<Tried | null>(null), late = $state(false), of = $state(''), seen = $state(0)
  async function time(folders?: string[]) {
    const asked = of = JSON.stringify(folders ?? '')
    tried = null; late = false; seen = 0
    // Nobody has to wait for it.
    setTimeout(() => { if (of === asked) late = true }, 15_000)
    const far = setInterval(async () => { const f = await api.get<Schemas['SoFar'] | null>('/scans/try').catch(() => null); if (f && of === asked) seen = f.videos }, 200)
    try {
      // The look that found the videos is the best measure there is.
      const first = folders ? [] : (await api.get<Schemas['PastScan'][]>('/scans')).filter(s => !s.error && s.found.files > 0 && s.found.files >= videos / 2).map(s => ({ videos: s.found.files, folders: s.found.folders, took_ms: s.took_ms, whole: true }))
      const got = first.sort((a, b) => b.took_ms - a.took_ms)[0] ?? await api.post<Tried>('/scans/try', folders ? { folders } : {})
      if (of === asked) tried = got
    } catch { if (of === asked) late = true }
    clearInterval(far)
  }
  const lookIn = $derived(sure ? JSON.stringify(mine.filter(f => f.copy && f.here).map(f => f.here)) : '')
  $effect(() => { const f = lookIn; if (f && f !== untrack(() => of)) untrack(() => time(JSON.parse(f))) })
  $effect(() => {
    if (step !== 'arrivals' || !app.jobs || of) return
    // After a reload during the copy its folders are known, though they aren't in the library yet.
    const f = copying ? stash?.folders.filter(f => f.copy && f.here).map(f => f.here) : undefined
    if (f?.length || !copying && folders.length && !scans) untrack(() => time(f))
  })
  const roughly = $derived(!tried ? '' : !tried.whole ? 'over a minute' : tried.took_ms < 1000 ? 'under a second' : tried.took_ms < 1500 ? 'about a second' : `about ${Math.round(tried.took_ms / 1000)} seconds`)
  const suits = $derived(!tried ? '' : !tried.whole ? 'Nightly suits a library like that.' : tried.took_ms < 15_000 ? 'Every 5 minutes is fine.' : tried.took_ms < 120_000 ? 'Hourly suits that well.' : 'Nightly suits that well.')
  // The arch counts the files as they are gone through. A look that was over before this page opened is shown once more, at
  // its own pace where that can be followed.
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches, count = new Tween(0, { duration: 0, easing: linear })
  const files1 = $derived(tried?.videos ?? (scan?.files || seen)), swept = $derived(tried ? count.current / Math.max(1, tried.videos) : inStash || there ? Math.min(.97, count.current / Math.max(inStash, there)) : null)
  $effect(() => { if (step !== 'arrivals') { count.set(0, { duration: 0 }); return } const to = files1, end = tried; count.set(to, { duration: still ? 0 : end ? Math.min(2500, Math.max(1100, end.took_ms)) : 250 }) })
  // Where they are, as a tree. Of each folder that is gone through here, also when that was before this page opened.
  let grown = $state.raw<Schemas['ScanTree'][]>([])
  const own1 = $derived<string[]>(of && of !== '""' ? JSON.parse(of) : folders.map(f => f.path))
  const trees = $derived(grown.filter(t => own1.includes(t.path))), odd = $derived(tried ? troubles(trees) : null), nowIn = $derived(trees.find(t => !t.done)?.now ?? '')
  $effect(() => {
    if (step !== 'arrivals') return
    const ended = !!tried
    let on = true, next: ReturnType<typeof setTimeout>
    const ask = async () => { const t = await api.get<Schemas['ScanTree'][]>('/scans/tree').catch(() => null); if (!on) return; if (t) grown = t; if (!ended) next = setTimeout(ask, 250) }
    ask()
    return () => { on = false; clearTimeout(next) }
  })
  // On the last page one's own covers take the place of the made-up ones, once there are enough. Not where others may look on.
  let covers1 = $state.raw<string[]>([])
  const shy = $derived(device.sfw || device.sfwStart), enough = $derived(Math.min(12, Math.ceil(videos * .6))), mix = Math.floor(Math.random() * 1e6)
  $effect(() => {
    if (step !== 'ready' || shy || !videos) return
    let on = true, next: ReturnType<typeof setTimeout>
    const ask = async () => {
      const got = await api.post<Schemas['Page']>('/scenes/query', { filter: { not: { field: 'cover', op: 'is_null' } }, sort: 'random', seed: mix, limit: 30 }).catch(() => null)
      if (!on) return
      if (got) covers1 = [...new Set([...untrack(() => covers1), ...got.items.flatMap(s => s.cover ? [s.cover] : [])])].slice(0, 30)
      if (untrack(() => covers1.length) < 30) next = setTimeout(ask, 4000)
    }
    ask()
    return () => { on = false; clearTimeout(next) }
  })
  const NONE: string[] = []
  const choosable = $derived(!!tried || late || !folders.length && !of)
  const few = (all: string[]) => all.length > 4 ? `${all.slice(0, 3).join(', ')} and ${all.length - 3} more` : all.join(', ')
  const LOOK = { often: 'A new video is here within 5 minutes.', hourly: 'A new video is here within the hour.', nightly: 'New videos are here in the morning.', never: 'Only when you press Look now, in Settings.' }

  // Details: which databases are asked, and what happens with what they say.
  let services = $state.raw<Schemas['Known'][]>([]), waiting = $state(0), tags = $state(0)
  const keyed = $derived(services.filter(s => s.has_key)), asked1 = $derived(keyed.map(s => s.name).join(keyed.length === 2 ? ' and ' : ', '))
  const readKeys = async () => { try { services = await api.get<Schemas['Known'][]>('/services'); const n = await api.get<Schemas['NewScenes']>('/new-scenes'); waiting = n.scenes.length + n.more; tags = (await api.get<Schemas['Tags']>('/tags')).tags.length } catch (e) { wrong = (e as Error).message } }
  $effect(() => { if (step === 'details' || step === 'ready') untrack(readKeys) })
  const FILLS = [['auto', 'check', 'Fill in what is certain', 'That is when the file itself is recognised, or its name and length both fit. The rest waits for you.'], ['ask', 'people', 'Ask me first', 'Alcova looks the details up, and they wait until you say yes.'], ['no', 'minus', 'Do nothing', 'New videos are only listed. You look them up when you like.']] as const

  // Whoever adds a key wants it used, so that is chosen at first. So are its tags in a library without any: otherwise no video would get one. Nobody is asked anything before the next step.
  let decided = false
  const toFill = () => doing(async () => {
    if (!decided && set?.new_files === 'no' && place(app.me?.setup) <= at) set = await api.change<Schemas['Settings']>('/settings', { new_files: 'auto', ...(!tags && !inStash && !stash?.address && { new_tags: true }) })
    decided = true; await go(at, 'fill')
  })

  // The files Alcova makes. What one takes was measured on a large library: a preview, the timeline and the small pictures.
  const made = $derived(set ? videos * ((set.previews ? 940_000 : 0) + (set.sprites ? 340_000 : 0) + 200_000) + (set.previews ? moments * set.moment_seconds * 60_000 : 0) : 0)
  const home = $derived(storage?.folders.find(f => f.kind === 'previews')), tight = $derived(home?.room != null && made > home.room)
  let choosing = $state(false)
  const keep = async (all?: string) => { storage = await api.put<Schemas['Storage']>('/folders', all ? { all } : {}); choosing = false }
  const POWER = { low: ['Uses at most a quarter of the processor.', 'Quiet, but takes the longest. For a server that does a lot else.'], half: ['Uses at most half of the processor.', 'A middle way, if the fans get loud with Fully.'], all: ['Uses the whole processor while nothing else needs it.', 'Done soonest. You may hear the fans until it is.'] }

  // The plugin that finds moments. A test of its speed goes on while the setup does, and what suits this hardware is taken when it ends.
  let plugin = $state.raw<Schemas['Plugin'] | null>(null), trial = $state<Schemas['Trial'] | null>(null), wanted = $state(false), machine = $state.raw<Schemas['Worker'] | null>(null), before = { state: 'no', at: 0 }
  const uses = $derived(plugin?.state === 'on'), newest = $derived(trial?.tried[0]), best = $derived(newest?.options[newest.suggested])
  const readPlugin = async () => { try { plugin = (await api.get<Schemas['Plugin'][]>('/plugins')).find(p => p.asks?.adds.includes('moments')) ?? null; wanted ||= plugin?.state === 'on'
    if (uses && plugin!.trial) trial = await api.get<Schemas['Trial']>(`/plugins/${plugin!.id}/trial`); if (plugin?.place === 'away') machine = (await api.get<Schemas['Worker'][]>('/workers')).find(w => plugin!.workers.includes(w.id)) ?? null } catch (e) { wrong = (e as Error).message } }
  let ready1 = $state(false)
  $effect(() => { if (at >= PLUGINS) untrack(async () => { if (!ready1) { await readPlugin(); ready1 = true } }) })
  $effect(() => { if (!uses || !trial || trial.state === 'no' || step === 'plugins' && page === 'test') return; const id = plugin!.id, t = setInterval(async () => { try { trial = await api.get<Schemas['Trial']>(`/plugins/${id}/trial`) } catch { /* the next one asks again */ } }, 2500); return () => clearInterval(t) })
  $effect(() => { const t = trial; if (!t) return; untrack(async () => {
    const ended = before.state !== 'no' && t.state === 'no' && !t.error && t.tried[0] && t.tried[0].at !== before.at
    before = { state: t.state, at: t.state === 'no' || !before.at ? t.tried[0]?.at ?? 0 : before.at }
    if (ended && plugin) try { plugin = await api.put<Schemas['Plugin']>('/plugins/' + plugin.id, { settings: t.tried[0].options[t.tried[0].suggested].settings }) } catch (e) { wrong = (e as Error).message }
  }) })
  const code = local ? null : qr(location.origin)

  const SHOWN = ['aurora', 'midnight', 'nightfall', 'lapis', 'sprout', 'ember', 'blossom', 'outrun'], themes = THEMES.filter(t => SHOWN.includes(t.id))
  const list = $derived<[string, number][]>([
    [coming ? copy?.state === 'failed' ? 'The copy from Stash didn’t finish' : `${videos ? num(videos) : 'Your'} videos from Stash. ${chosen.short}` : videos ? `${num(videos)} ${videos === 1 ? 'video' : 'videos'} in ${folders.length} ${folders.length === 1 ? 'folder' : 'folders'}` : folders.length ? 'No videos found yet' : 'No videos yet. Add a folder whenever you like', 1],
    [set ? { often: 'New videos are looked for every 5 minutes', hourly: 'New videos are looked for every hour', nightly: 'New videos are looked for every night', never: 'New videos are only looked for when you ask' }[set.check] : '', 2],
    [keyed.length && set ? `Details from ${asked1}. ${{ auto: 'What is certain is filled in', ask: 'Nothing is filled in before you say so', no: 'Only when you ask' }[set.new_files]}` : 'No databases for details yet', 3],
    [(set?.previews && set.sprites ? 'Previews and timeline pictures' : set?.previews ? 'Previews' : set?.sprites ? 'Timeline pictures' : 'No previews') + (home?.chosen || storage?.set.all ? `, kept in ${storage?.set.all ?? home?.path}` : ''), 4],
    [uses ? `${plugin!.name}, on ${plugin!.place === 'away' ? machine?.name ?? 'another computer' : 'this server'}` + (trial && trial.state !== 'no' ? '. Its speed test goes on' : '') : 'No plugins for now', PLUGINS],
  ])
  const back = () => { if (step === 'library' && page in BEFORE) go(at, BEFORE[page]); else if (step === 'plugins' && page === 'test') go(at, 'where'); else if (page && !(step === 'library' && folders.length)) go(at); else go(at - 1, STEPS[at - 1][0] === 'files' ? 'making' : STEPS[at - 1][0] === 'details' && keyed.length ? 'fill' : '') }
  // The account is made once, and a library's folders are where it began.
  const first = $derived(at === 1 && !(page && (!folders.length || page in BEFORE)))
</script>
{#snippet nav(next: string, press: () => unknown, skip?: [string, () => unknown], off = false)}
  <div class="nav"><button class="go" disabled={busy || off} onclick={press}>{next}</button>{#if skip}<button class="quiet" disabled={busy} onclick={skip[1]}>{skip[0]}</button>{/if}{#if at && !first}<button class="quiet" disabled={busy} onclick={back}>Back</button>{/if}</div>
{/snippet}
{#snippet choice(icon: string, title: string, says: string, press: () => unknown)}<button class="opt" onclick={press}><Icon name={icon} /><span><b>{title}</b><span>{says}</span></span></button>{/snippet}
{#snippet meter(c: Schemas['Copying'])}{@const s = far(c)}<progress max={1} value={s ?? undefined} aria-label="Copying from Stash"></progress>{/snippet}
{#snippet flip(label: string, help: string, now: boolean, press: () => unknown)}<div class="set1"><div><h3>{label}</h3><p>{help}</p></div><button class="flip" type="button" role="switch" aria-checked={now} aria-label={label} onclick={press}><i></i></button></div>{/snippet}
<div class="setup" class:choosing={adding || choosing || page === 'file' && browsing}>
  <div class="left">
    <div class="where1"><span class="logo"><Logo /></span><ol class="way" aria-label="Step {at + 1} of {STEPS.length}: {STEPS[at][1]}">{#each STEPS as [id], i (id)}<li class:was={i < at} class:now={i === at}></li>{/each}</ol></div>
    <main class="step" bind:this={box}>{#key step + page + picks}<div class="in">
      {#if step === 'account'}
        <h1 tabindex="-1">Welcome to Alcova</h1><p class="lead">A fast, private home for your video library. Setting it up takes a few minutes, and you can change everything later.</p>
        <form onsubmit={begin}>
          <label>Name<input type="text" bind:value={name} autocomplete="username" autocapitalize="off" required maxlength="60" /></label>
          {#if !open}<label>Password<input type="password" bind:value={password} autocomplete="new-password" placeholder="At least 8 characters" required minlength="8" /></label>{/if}
          <div class="sets">{@render flip("Don't ask me to sign in", open ? 'Everyone who can reach this server can then use it as you.' : 'Only for a server nobody else can reach.', open, () => (open = !open))}</div>
          {@render problem()}
          <div class="nav"><button class="go" disabled={busy}>Get started</button></div>
        </form>
      {:else if step === 'library' && (page === 'coming' || coming && !(page in BEFORE && page))}
        <h1 tabindex="-1">{copied ? 'Your library is here' : copying ? 'Copying your library' : 'The copy didn’t finish'}</h1><p class="lead">{copied ? 'All of it was compared with Stash, value by value.' : copying ? 'It goes on while you set up the rest, also when you close this page. Nothing in Stash changes.' : 'Nothing of it was kept, and nothing changed in Stash.'}</p>
        <div class="body">
          {#if copying && copy}<div class="sets"><div class="set1 tall"><div role="status"><h3>{PHASES[copy.phase ?? ''] ?? 'Waiting to start'}</h3><p>{reach(copy, now) || 'Just started'}</p></div>{@render meter(copy)}</div></div>
            {#if copy.phase !== 'saving' && copy.phase !== 'finishing'}<div><button class="do" disabled={busy} onclick={drop}>Cancel the copy</button></div>{/if}
          {:else if !copied && copy?.error}<p class="wrong" role="alert">{copy.error}</p>
          {:else if copied && copy?.counts}<StashReport {copy} /><p class="note">You find this again under Settings, Connect to Stash.</p>{/if}
          {@render problem()}
        </div>
        {#if copying || copied}{@render nav('Continue', stash?.then || stash?.left ? on : () => go(at, 'after'))}{:else}{@render nav('Try again', async () => { await known(); go(at, from) }, ['Add videos later', on])}{/if}
      {:else if step === 'library' && page === 'connect'}
        <h1 tabindex="-1">Connect to Stash</h1><p class="lead">Alcova reads your library from Stash. Nothing in Stash changes, and you see what was found before anything is copied.</p>
        <form onsubmit={connect} autocomplete="off">
          {#if looking || near}<div class="near" role="group" aria-label="Stash nearby"><p role="status">{looking === 'network' ? 'Looking on your network…' : looking ? 'Looking for Stash…' : near!.length ? 'Found nearby:' : 'No Stash found nearby.'}</p>
            {#if !looking}{#each near! as s (s.address)}<button class="opt" type="button" aria-pressed={address === s.address} onclick={() => (address = s.address)}><Icon name={address === s.address ? 'check' : 'library'} /><span><b>{s.address}</b><span>{s.here ? 'On this computer' : 'On your network'}{s.needs_key ? '. Asks for its API key' : ''}</span></span></button>{/each}
              <button class="link" type="button" onclick={() => look(true)}>Look on my network</button>{/if}</div>{/if}
          <label>Address of Stash<input type="text" inputmode="url" bind:value={address} placeholder="stash:9999" autocapitalize="off" spellcheck="false" required /></label>
          <label><span>API key <small>{stash?.has_key ? 'kept. Type a new one to replace it' : 'if your Stash asks for a password'}</small></span><input type="password" bind:value={key} autocomplete="off" maxlength="3999" placeholder="In Stash: Settings, Security" /></label>
          <p class="note">The key stays on this server and is never shown again.</p>
          <div><button class="link" type="button" onclick={toFile}>My Stash doesn't run any more</button></div>
          {@render problem()}
          <div class="nav"><button class="go" disabled={busy}>{busy ? 'Connecting…' : 'Connect'}</button><button class="quiet" type="button" disabled={busy} onclick={back}>Back</button></div>
        </form>
      {:else if step === 'library' && page === 'file'}
        <h1 tabindex="-1">Choose Stash's database</h1><p class="lead">Your whole library is in one file, so Stash needn't run. Alcova only reads it, and you see what was found before anything is copied.</p>
        <div class="body">
          {#if !browsing}<div class="near" role="group" aria-label="Databases of Stash"><p role="status">{!kept ? 'Looking in the usual places…' : kept.length ? 'Found on this computer:' : 'None found in the usual places. Stash calls it stash-go.sqlite.'}</p>
              {#each kept ?? [] as f (f.path)}<button class="opt" disabled={busy || f.too_old} onclick={() => doing(() => open1(f.path))}><Icon name="library" /><span><b class="path">{f.path}</b><span>{f.too_old ? 'From an older Stash. Update that Stash and start it once, then try again.' : `${num(f.scenes)} ${f.scenes === 1 ? 'video' : 'videos'}, last changed ${ago(f.changed_at)}`}</span></span></button>{/each}</div>
            <div><button class="do more" disabled={busy} onclick={() => { browsing = true; wrong = '' }}>Choose another file</button></div>
          {:else}<Folders files say="Pick the database in Stash's folder. Stash calls it stash-go.sqlite." choose={open1} cancel={() => (browsing = false)} />{/if}
          <p class="note">If Alcova runs in a container, share Stash's folder with it first. Being able to read it is enough.</p>
          {@render problem()}
        </div>
        {#if !browsing}<div class="nav"><button class="quiet" disabled={busy} onclick={back}>Back</button></div>{/if}
      {:else if step === 'library' && page === 'found' && found}
        <h1 tabindex="-1">Found your library</h1><p class="lead">{wrongs.length ? 'Alcova needs to know where these folders are on this computer.' : 'Alcova tried a few files in every folder, to be sure they are the same ones.'}</p>
        <div class="body">
          <ul class="sets list">{#each mine as f, i (f.stash)}<li class:off={!f.copy}>{#if wrongs.includes(f)}<Icon name="library" />{:else}<span class="ok"><Icon name="check" /></span>{/if}<div><b class="path">{f.stash}</b>
              <small>{!f.copy ? 'Stays in Stash' : `${f.here === f.stash ? '' : `Here it is ${f.here}. `}${f.tried ? `${num(f.found)} of ${num(f.tried)} files tried are there` : 'Nothing to try in it'}`}</small>
              {#if pointing === i}<Folders choose={async at => { f.here = at; f.copy = true; await check(); pointing = -1 }} cancel={() => (pointing = -1)} />
              {:else}<span class="under"><button class="link" onclick={() => (pointing = i)}>{wrongs.includes(f) ? 'Show where it is' : 'Another folder'}</button>{#if mine.length > 1}<button class="link" onclick={() => (f.copy = !f.copy)}>{f.copy ? 'Leave it out' : 'Bring it along'}</button>{/if}</span>{/if}</div></li>{/each}</ul>
          <StashPictures bind:folder={blobs} bind:generated bind:own bind:busy={seeking} known={stash?.pictures} web={!!stash?.address} />
          <p class="note">Ratings, plays, performers, tags, moments and saved filters come along, and every value is compared afterwards.{found.plugin_tags.length ? ` Tags that ${found.plugin_tags.map(p => p.plugin).join(' and ')} made for itself stay in Stash.` : ''}</p>
          {#if found.skips?.length}<details class="note"><summary>What Stash skips, Alcova skips too ({found.skips.length})</summary><ul>{#each found.skips as p (p)}<li><code>{p}</code></li>{/each}</ul></details>{:else if !found.skips}<p class="note">Was Stash told to skip some files? Its database doesn't say, so name those under Settings, Folders and files.</p>{/if}
          {#each found.warnings.filter(w => w.startsWith('Stash skips')) as w (w)}<p class="note warn">{w}.</p>{/each}
          {#if found.left_out.length}<details class="note"><summary>What stays in Stash ({found.left_out.length})</summary><ul>{#each found.left_out as l (l)}<li>{l}</li>{/each}</ul></details>{/if}
          {@render problem()}
        </div>
        {#if pointing < 0 && !seeking}{@render nav('Copy my library', () => (wrongs.length ? (wrong = `Show where ${wrongs[0].stash} is first, or leave it out.`) : mine.some(f => f.copy) ? bring() : (wrong = 'Bring at least one folder along.')))}{/if}
      {:else if step === 'library' && page === 'after'}
        <h1 tabindex="-1">And after that?</h1><p class="lead">{copied ? 'Your library is here.' : 'Your library is being copied.'} You decide what happens with Stash from now on, and can change it later.</p>
        <div class="body" role="radiogroup" aria-label="After the copy">
          {#each WAYS as w (w.id)}{@const no = w.id === 'both' && !stash?.address}<div class="sort1" class:on={way === w.id}><button class="opt" role="radio" aria-checked={way === w.id} disabled={no} onclick={() => (way = w.id)}><Icon name={w.icon} /><span><b>{w.name}</b><span>{no ? 'Needs the address of Stash.' : w.says}</span></span></button>
            {#if way === w.id}<dl>{#each w.when as [a, b] (a)}<div><dt>{a}</dt><dd>{b}</dd></div>{/each}</dl>{/if}</div>{/each}
          {@render problem()}
        </div>
        {@render nav('Continue', after)}
      {:else if step === 'library' && !picks}
        <h1 tabindex="-1">Where are your videos?</h1><p class="lead">Alcova can start from your folders, or bring over everything you built up in Stash.</p>
        <div class="body">
          {@render choice('library', 'In folders', 'Pick them, and Alcova finds the videos in them.', () => { adding = true; go(at, 'folders') })}
          {@render choice('new', 'In Stash', 'Bring your library along, with performers, tags, ratings and history. You can keep using Stash.', toStash)}
          {@render problem()}
        </div>
        <div class="nav"><button class="quiet" disabled={busy} onclick={on}>Add videos later</button></div>
      {:else if step === 'library'}
        <h1 tabindex="-1">Add your folders</h1><p class="lead">Folders inside them are included. Alcova only reads your videos: it never changes, renames or moves one.</p>
        <div class="body">
          {#if folders.length}<ul class="sets list">{#each folders as f (f.id)}<li><Icon name="library" /><div><b class="path">{f.path}</b><small>{f.connected ? `${num(f.scenes)} ${f.scenes === 1 ? 'video' : 'videos'}${scans || left ? ' so far' : ''}` : "Can't be reached. Is its disk connected?"}</small></div><button class="link" disabled={busy} aria-label="Take {f.path} out" onclick={() => remove(f)}>{removing === f.id ? 'Take it out?' : 'Take out'}</button></li>{/each}</ul>{/if}
          {#if adding || !folders.length}<Folders choose={add} cancel={() => { adding = false; if (!folders.length) go(at) }} /><p class="note">These are the folders on the server, not on the device you hold.</p>
          {:else}<div><button class="do more" onclick={() => (adding = true)}><Icon name="plus" />Add another folder</button></div>{/if}
          {@render problem()}
        </div>
        {#if folders.length && !adding}{@render nav('Continue', on)}{/if}
      {:else if step === 'arrivals' && set}
        <h1 tabindex="-1">When new videos arrive</h1><p class="lead">Put a video in one of your folders, and Alcova finds it by itself. How often should it look?</p>
        <div class="body">
          {#if folders.length || of}<div class="sets" class:lit={!!tried} role="status">{#if tried}<div class="set1 tall"><div><h3>Going through all your videos takes {roughly}</h3><p>It can take longer when the disk was asleep or is busy. Most looks are quicker, as they only check which folders changed. {suits}</p>{#if odd?.bad.length}<p class="odd1">Couldn’t be read: <b>{few(odd.bad)}</b>. Is the disk connected, and may Alcova read it?</p>{/if}{#if odd?.empty.length}<p class="odd1">No videos in <b>{few(odd.empty)}</b>.</p>{/if}</div></div>
            {:else if late}<p class="trying">Trying how long it takes to go through your videos needs longer. You can choose now, and change it later in Settings.</p>
            {:else}<p class="trying"><i></i>{scans ? `Finding your videos${scan?.files ? `, ${num(scan.files)} so far` : ''}. You can go on meanwhile` : 'Trying how long it takes to go through your videos'}</p>{/if}</div>{/if}
          <div class="sets"><div class="set1 tall" class:waits={!choosable}><div><h3>Look for new files</h3><p>{LOOK[set.check]}</p></div><div class="seg" role="group" aria-label="Look for new files">{#each [['often', '5 min'], ['hourly', 'Hourly'], ['nightly', 'Nightly'], ['never', 'Never']] as const as [v, t] (v)}<button aria-pressed={set.check === v} disabled={!choosable} onclick={() => change({ check: v })}>{t}</button>{/each}</div></div></div>
          {@render problem()}
        </div>
        {@render nav('Continue', on)}
      {:else if step === 'details' && set && !page}
        <h1 tabindex="-1">Fill in the details</h1><p class="lead">Databases such as StashDB know many scenes by a fingerprint of the file. Alcova can ask them for titles, performers, studios and tags. You need a free account there and its API key.</p>
        <div class="body"><SetupKeys bind:services stash={!!stash?.address} />
          <p class="note">They get the fingerprints of your new files, and words from a file's name if it isn't known. Keys stay on this server.</p>
          {@render problem()}
        </div>
        {@render nav(keyed.length ? 'Continue' : 'Skip for now', () => keyed.length ? toFill() : on())}
      {:else if step === 'details' && set}
        <h1 tabindex="-1">When a new video is found</h1><p class="lead">Alcova asks {asked1} about it. What should happen with the answer?</p>
        <div class="body"><div class="fills" role="radiogroup" aria-label="When a new video is found">{#each FILLS as [v, icon, title, says] (v)}<div class="sort1" class:on={set.new_files === v}><button class="opt" role="radio" aria-checked={set.new_files === v} onclick={() => change({ new_files: v })}><Icon name={icon} /><span><b>{title}</b><span>{says}</span></span></button></div>{/each}</div>
          {#if waiting}<p class="note">{num(waiting)} {waiting === 1 ? 'video was' : 'videos were'} found already that {waiting === 1 ? 'has' : 'have'} no details yet. {set.new_files === 'no' ? 'They wait' : 'Alcova starts with them after this step'}{set.new_files === 'no' ? ' under Library, New scenes.' : '.'}</p>{/if}
          {#if set.new_files !== 'no'}<div class="sets">{@render flip("Add tags you don't have yet", set.new_tags ? 'Tags come along with the videos that have them.' : tags ? `You have ${num(tags)} ${tags === 1 ? 'tag' : 'tags'}. Videos only get those.` : inStash || stash?.address ? 'Videos only get the tags you had in Stash.' : "You have no tags yet, so videos won't get any.", set.new_tags, () => change({ new_tags: !set!.new_tags }))}</div>{/if}
          <p class="note">{#if set.new_files !== 'no'}When Alcova isn't sure which one it is, it asks you, under Library, <b>New scenes</b>. {/if}What you filled in yourself is never replaced, and everything Alcova fills in can be undone.</p>
          {@render problem()}
        </div>
        {@render nav('Continue', on)}
      {:else if step === 'files' && set && !page}
        <h1 tabindex="-1">What Alcova makes</h1><p class="lead">Small files that make browsing nice. These choices suit most libraries, so you can just continue.{stash?.generated ? ' What Stash made already is used, so only the rest is made.' : ''}</p>
        <div class="body">
          <div class="sets">{@render flip('Previews', 'Short clips that play when you point at a video.', set.previews, () => change({ previews: !set!.previews }))}{@render flip('Timeline pictures', 'Show where you are when you drag through a video.', set.sprites, () => change({ sprites: !set!.sprites }))}</div>
          {#if set.previews}<div class="sets"><div class="set1 tall"><div><h3>Clips of moments</h3><p>A moment is a place in a video that you mark and name, like the solo below. Later you can jump right to it, or see all solos together.</p></div>
            <div class="moments" role="img" aria-label="An example: a video with a song at 3:05, a solo at 18:40 and applause at 28:30"><div class="film">{#each [0, 0, 1, 1, 2, 2, 1, 1, 1, 2, 2, 3] as p, i (i)}<i style="background-image:url({concert});background-position:{p % 2 * 100}% {p > 1 ? 100 : 0}%"></i>{/each}</div><em style="width:{2 + Math.min(60, set.moment_seconds) * .55}%"></em>{#each [['Song', 9, '3:05'], ['Solo', 55, '18:40'], ['Applause', 84, '28:30']] as const as [t, l, when] (t)}<span class:on={t === 'Solo'} style="left:{l}%"><b>{t}</b><small>{when}</small></span>{/each}</div>
            <p>{moments ? `Your library has ${num(moments)} of them.` : 'You have none yet: you add them while you watch, or a plugin suggests them.'} Each gets a short clip, so you see what it is.</p></div>
            <div class="set1 wraps"><div><h3>Length of each clip</h3></div><div class="seg" role="group" aria-label="Length of each clip">{#each [5, 10, 20] as n (n)}<button aria-pressed={set.moment_seconds === n} onclick={() => change({ moment_seconds: n })}>{n} s</button>{/each}</div></div></div>{/if}
          {@render problem()}
        </div>
        {@render nav('Continue', () => go(at, 'making'))}
      {:else if step === 'files' && set}
        <h1 tabindex="-1">Making those files</h1><p class="lead">{stash?.generated ? 'Stash made most of them already. Alcova only makes what is missing, now and for new videos.' : 'It takes the server a while to go through a whole library, often hours. After that, only new videos need it.'}</p>
        <div class="body">
          <div class="sets"><div class="set1 tall"><div><h3>How hard may the server work on it?</h3><p>Playing a video and other programs always come first, whatever you choose.</p></div>
            <div class="seg" role="group" aria-label="How hard may the server work on it?">{#each [['low', 'Gently'], ['half', 'Normally'], ['all', 'Fully']] as const as [v, t] (v)}<button aria-pressed={set.power === v} onclick={() => change({ power: v })}>{t}</button>{/each}</div>
            <div class="cores" aria-hidden="true">{#each Array(8) as _, i (i)}<i class:on={i < { low: 2, half: 4, all: 8 }[set.power]} style="--d:{i * .13}s"></i>{/each}</div>
            <p role="status"><b>{POWER[set.power][0]}</b> {POWER[set.power][1]}</p></div></div>
          <div class="sets"><div class="set1 tall"><div><h3>Keep the files in</h3><p class="path">{storage?.set.all ?? home?.path}</p>{#if home?.room != null}<p>{bytes(home.room)} free</p>{/if}{#if storage?.moving?.error}<p role="alert">{storage.moving.error}</p>{/if}</div>
            {#if choosing}<Folders say="Choose an empty folder. It can be on another disk or a network disk." choose={keep} cancel={() => (choosing = false)} />
            {:else}<div class="buttons"><button class="do" onclick={() => (choosing = true)}>Choose another folder</button>{#if storage?.set.all}<button class="do" disabled={busy} onclick={() => doing(() => keep())}>Back to Alcova's own folder</button>{/if}</div>{/if}</div></div>
          {#if tight}<p class="note warn" role="status">This may not fit there. Choose a folder with more room, or go back and turn previews off.</p>{/if}
          <p class="note">You can use Alcova all the while. Videos play before their preview is made.</p>
          {@render problem()}
        </div>
        {#if !choosing}{@render nav(videos ? 'Start making my library' : 'Continue', on)}{/if}
      {:else if step === 'plugins'}{#if ready1}<SetupPlugins {page} {videos} bind:plugin bind:trial bind:wanted bind:machine {nav} to={p => go(at, p)} {on} />{/if}
      {:else if step === 'look'}
        <h1 tabindex="-1">Make it yours</h1><p class="lead">Pick a look for this device. Your phone or TV can have another one.</p>
        <div class="body">
          <div class="seg" role="group" aria-label="Colours">{#each [['dark', 'Dark'], ['light', 'Light'], ['auto', 'Like the device']] as [v, t] (v)}<button aria-pressed={device.mode === v} onclick={() => device.set('mode', v)}>{t}</button>{/each}</div>
          <div class="themes" role="group" aria-label="Theme">{#each themes as t (t.id)}<button class="theme1" data-theme={t.id} data-mode={device.dark ? 'dark' : 'light'} aria-pressed={device.theme === t.id} onclick={() => device.set('theme', t.id)}><span class="dots" aria-hidden="true"><i></i><i></i><i></i></span><b>{t.name}</b><small>{t.hint}</small></button>{/each}</div>
          <div class="sets">{@render flip('Start in SFW mode', 'For a shared room. Pictures and names are covered until you turn it off with the eye at the top, or in the menu on a phone.', device.sfwStart, () => device.set('sfwStart', !device.sfwStart))}</div>
          <p class="note">There are more themes, and you can make your own, in Settings.</p>
        </div>
        {@render nav('Continue', on)}
      {:else if step === 'ready'}
        <h1 tabindex="-1">Ready, {app.me?.name}</h1><p class="lead">{videos ? 'Your library fills up while you look around. You can close this page: the server carries on.' : 'Your library is empty for now. Everything here can be changed in Settings.'}</p>
        <div class="body"><ul class="sets list">{#each list as [t, to] (to)}<li><span class="ok"><Icon name="check" /></span><div>{t}</div><button class="link" aria-label="Change: {t}" onclick={() => go(to)}>Change</button></li>{/each}</ul>
          {#if copied && copy?.counts}<details class="note came"><summary>What came over from Stash: {num(copy.counts.scenes.new + copy.counts.scenes.existing)} scenes, and nothing differed</summary><StashReport {copy} /><p>You find this again under Settings, Connect to Stash.</p></details>{/if}
          {#if code}<div class="sets qr1"><svg viewBox="-3 -3 {code.length + 6} {code.length + 6}" role="img" aria-label="QR code with the address of this server"><path d={drawn(code)} /></svg><div><h3>Open it on your phone</h3><p>Point its camera at this code, on the same network. {app.me?.has_password ? 'It only holds the address, so you sign in there as here.' : 'It holds the address, and nothing else.'}</p></div></div>
          {:else if local}<p class="note qr1">To open Alcova on your phone, use this computer's address on your network instead of {location.hostname}.</p>{/if}
          {@render problem()}</div>
        {@render nav('Open my library', () => done())}
      {/if}
    </div>{/key}</main>
  </div>
  <div class="right">
    <div bind:this={arch}><SetupArch mine={step === 'ready' && !shy && covers1.length >= enough ? covers1 : NONE} trees={step === 'arrivals' ? trees : []} reads={tried ? '' : nowIn} facts={{ on: !!keyed.length, then: page === 'fill' ? set?.new_files : undefined }} sweep={step === 'arrivals' && (tried || !late && (of || scans)) ? swept : undefined} plug={{ on: wanted, there: machine?.name ?? (page === 'where' && plugin?.place === 'away' ? 'Other computer' : ''), state: trial && trial.state !== 'no' ? 'run' : best ? 'done' : 'no', part: trial?.done ?? 0, time: best ? takes(best.seconds) : '', with: best ? inWords(best.settings as Record<string, unknown>) : '' }} shows={step === 'plugins' ? page === 'where' ? 'where' : page === 'test' ? 'test' : 'plug' : step === 'details' ? 'facts' : step === 'library' && page in BEFORE && page && page !== 'found' ? page === 'after' ? way : 'link' : step === 'files' ? home?.room != null && home.size && videos ? 'room' : 'wall' : step === 'look' || step === 'ready' ? 'library' : 'wall'} room={home?.room != null && home.size ? { made, free: home.room, size: home.size } : null}
      big={page === 'found' && inStash ? num(inStash) : step === 'arrivals' && files1 ? num(Math.round(count.current)) : at > 0 && at < 3 && videos ? num(videos) : ''} small={page === 'found' && inStash ? 'videos in Stash' : step === 'arrivals' && files1 ? tried && swept === 1 ? `videos in ${num(tried.folders)} ${tried.folders === 1 ? 'folder' : 'folders'} checked` : 'videos checked' : at > 0 && at < 3 && videos ? `${videos === 1 ? 'video' : 'videos'} found` : ''} /></div>
    {#if at > 1 && copy && (copying || copy.state === 'failed' && !copied)}<div class="doing">{#if copying}<b>Copying from Stash</b><small>{far(copy) == null ? '' : `${Math.round(far(copy)! * 100)}%`}</small><span class="phase">{[PHASES[copy.phase ?? ''] ?? 'Waiting to start', reach(copy, now)].filter(Boolean).join(', ')}</span>{@render meter(copy)}{:else}<b role="alert">The copy didn't finish</b><button class="link" onclick={() => go(1, 'coming')}>See why</button>{/if}</div>
    {:else if at > 1 && left && !(step === 'arrivals' && scans)}{@const all = (reads?.done ?? 0) + left}<div class="doing"><b>Reading your videos</b><small>{num(all - left)} of {num(all)}</small><progress max={all} value={all - left} aria-label="Reading your videos"></progress></div>{/if}
  </div>
</div>
{#snippet problem()}{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{/snippet}

<style>
  .setup { min-height: 100dvh; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); background: radial-gradient(900px 620px at 78% 40%, var(--glow), transparent 70%); font-size: 16px; line-height: 1.5; }
  .left { display: flex; flex-direction: column; min-height: 100dvh; padding: 30px clamp(24px, 6vw, 96px) 40px; }
  .where1 { display: flex; align-items: center; justify-content: space-between; }
  .way { display: flex; gap: 7px; margin: 0; padding: 0; list-style: none; }
  .way li { width: 13px; height: 17px; border-radius: 7px 7px 3px 3px; background: var(--up); transition: background .4s; } .way .was { background: color-mix(in srgb, var(--accent) 45%, var(--up)); } .way .now { background: var(--accent); }
  .step { flex: 1; display: flex; flex-direction: column; justify-content: center; width: 100%; max-width: 540px; margin: 0 auto; padding: 36px 0; }
  .in > :global(*) { animation: in .5s cubic-bezier(.2, .8, .2, 1) both; } .in > :global(:nth-child(2)) { animation-delay: .05s; } .in > :global(:nth-child(n + 3)) { animation-delay: .1s; }
  @keyframes in { from { opacity: 0; transform: translateY(12px); } }
  .in > :global(h1) { font-stretch: var(--tight); font-weight: 800; font-size: clamp(38px, 4.4vw, 58px); line-height: .98; text-wrap: balance; overflow-wrap: anywhere; outline: 0; }
  .in > :global(.lead) { margin-top: 14px; color: var(--dim); font-size: 17px; max-width: 48ch; text-wrap: pretty; }
  .in > :global(.body), form { margin-top: 28px; display: grid; gap: 12px; } form { gap: 16px; }
  .in > :global(.body > *), form > * { min-width: 0; }
  label { display: grid; gap: 6px; font-weight: 600; }
  input { width: 100%; height: 50px; padding: 0 15px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); font-size: 16px; }
  .sets { box-shadow: inset 0 0 0 1px var(--line); } .sets.lit { box-shadow: inset 0 0 0 2px var(--accent); }
  .nav { display: flex; align-items: center; gap: 10px; margin-top: 30px; } form .nav { margin-top: 12px; }
  .go { min-height: 50px; padding: 0 26px; border-radius: calc(25px * var(--rs)); background: var(--accent); color: var(--on); font-weight: 700; text-align: center; } .go:hover { filter: brightness(1.07); } .go:disabled { opacity: .6; }
  .quiet { min-height: 50px; padding: 0 16px; border-radius: calc(25px * var(--rs)); color: var(--dim); font-weight: 600; } .quiet:hover { color: var(--ink); background: var(--up); } .nav .quiet:first-child { margin-left: -16px; }
  .opt { display: flex; gap: 15px; align-items: flex-start; width: 100%; padding: 17px 18px; border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); text-align: left; } .opt:hover { background: var(--up); }
  .opt :global(svg) { flex: none; margin-top: 1px; color: var(--accent); } .opt b { display: block; font-weight: 680; font-size: 17px; line-height: 1.3; } .opt span span { display: block; margin-top: 2px; color: var(--dim); font-size: 15px; }
  .list { margin: 0; list-style: none; } .list li { display: flex; align-items: center; gap: 12px; padding: 12px 0; } .list li + li { border-top: 1px solid var(--line); } .list li > div { flex: 1; min-width: 0; } .list li > :global(svg) { flex: none; color: var(--accent); } .list small { display: block; color: var(--dim); overflow-wrap: anywhere; }
  .ok { display: flex; color: var(--good); } .link { flex: none; min-height: 44px; padding: 0 4px; color: var(--accent); font-weight: 600; } .link:hover { text-decoration: underline; } .path { font-weight: 600; overflow-wrap: anywhere; }
  progress { grid-column: 1/-1; width: 100%; height: 6px; accent-color: var(--accent); } .set1 progress { margin-top: 4px; } .list .link { margin-left: -4px; }
  .under { display: flex; flex-wrap: wrap; gap: 0 18px; } .off b { color: var(--dim); font-weight: 500; } .list li:has(.under) { align-items: flex-start; } .phase { grid-column: 1/-1; color: var(--dim); }
  .near { display: grid; gap: 8px; justify-items: start; } .near p { margin: 0; color: var(--dim); } .near .opt { padding: 12px 16px; } .near .opt[aria-pressed='true'] { box-shadow: inset 0 0 0 2px var(--accent); }
  .sort1 { border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); } .sort1 .opt { background: none; box-shadow: none; } .sort1.on { box-shadow: inset 0 0 0 2px var(--accent); } .opt:disabled { opacity: .5; }
  dl { margin: 0; padding: 0 18px 8px 57px; animation: in .35s both; } dl > div { display: grid; grid-template-columns: 1fr 1.15fr; gap: 16px; padding: 11px 0; border-top: 1px solid var(--line); font-size: 15px; line-height: 1.4; } dt { color: var(--dim); } dd { margin: 0; font-weight: 600; }
  details summary { cursor: pointer; min-height: 32px; } details ul { margin: 4px 0; padding-left: 20px; } label small { color: var(--dim); font-weight: 400; }
  .more { display: inline-flex; align-items: center; gap: 8px; }
  .note { color: var(--dim); font-size: 14.5px; } .warn { color: var(--warn); }
  .waits { opacity: .5; } .fills { display: grid; gap: 10px; }
  .trying { display: flex; align-items: center; gap: 10px; min-height: 84px; color: var(--dim); } .trying i { flex: none; width: 9px; height: 9px; border-radius: 50%; background: var(--accent); animation: pulse 1.4s infinite alternate; } @keyframes pulse { to { opacity: .2; } }
  .qr1 { display: flex; align-items: center; gap: 18px; padding: 16px 18px; } .qr1 svg { flex: none; width: 116px; height: 116px; color: #000; fill: currentColor; stroke: none; border-radius: calc(10px * var(--rs)); background: #fff; } .qr1 p { color: var(--dim); font-size: 15px; } p.qr1 { padding: 0; }
  .set1 p b { color: var(--ink); } .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  .moments { position: relative; padding-bottom: 46px; } .film { display: flex; height: 46px; border-radius: calc(9px * var(--rs)); overflow: hidden; } .film i { flex: 1; background-size: 340% 200%; }
  .moments span { position: absolute; top: 0; padding: 50px 0 0 7px; border-left: 2px solid var(--ink); font-size: 14px; line-height: 1.25; white-space: nowrap; } .moments span :is(b, small) { display: block; } .moments small { color: var(--dim); } .moments .on { border-color: var(--accent); } .moments .on b { color: var(--accent); }
  .moments em { position: absolute; top: 0; left: 55%; height: 46px; border-radius: 0 6px 6px 0; background: color-mix(in srgb, var(--accent) 45%, transparent); box-shadow: inset 0 0 0 2px var(--accent); transition: width .3s; }
  .cores { display: grid; grid-template-columns: repeat(8, 1fr); gap: 6px; } .cores i { position: relative; height: 26px; border-radius: 7px; background: var(--up); overflow: hidden; } .cores .on::after { content: ''; position: absolute; inset: 0; background: var(--accent); animation: core 1.5s var(--d) infinite alternate ease-in-out both; } @keyframes core { from { transform: translateY(38%); } to { transform: translateY(4%); } }
  .right { position: sticky; top: 0; height: 100dvh; display: grid; place-content: center; justify-items: center; gap: 22px; padding: 36px 48px; } .right > div:first-child { width: 470px; max-width: 42vw; display: grid; justify-items: center; }
  .doing { display: grid; grid-template-columns: auto auto; gap: 6px 14px; align-items: baseline; padding: 12px 18px; border-radius: calc(18px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); font-size: 14.5px; } .doing small { color: var(--dim); text-align: right; font-variant-numeric: tabular-nums; } .doing progress { grid-column: 1/-1; width: 100%; }
  :global(.arch-opens::view-transition-old(root)) { animation: none; }
  :global(.arch-opens::view-transition-new(root)) { animation: arch-opens 1.1s cubic-bezier(.7, 0, .2, 1) both; mix-blend-mode: normal; }
  @keyframes -global-arch-opens { from { clip-path: inset(var(--arch) round 300px 300px 26px 26px); } to { clip-path: inset(0 round 0); } }
  @media (max-width: 900px) {
    .qr1 { display: none; }
    .setup { display: flex; flex-direction: column; } .left { display: contents; } .where1 { order: 0; padding: 20px 24px 14px; }
    .right { order: 1; position: static; height: auto; padding: 0 24px; display: block; } .right > div:first-child { width: 100%; max-width: none; justify-self: auto; } .doing { margin: 10px auto 0; max-width: 560px; }
    .step { order: 2; flex: none; justify-content: flex-start; max-width: 600px; padding: 26px 24px 120px; }
    .in > :global(*) { animation-name: fade; } @keyframes fade { from { opacity: 0; } }
    .nav { position: fixed; z-index: 5; inset: auto 0 0; margin: 0 !important; padding: 12px 24px calc(12px + env(safe-area-inset-bottom)); background: var(--glass); backdrop-filter: blur(20px); } .go { flex: 1; } .nav .quiet:first-child { margin: 0; flex: 1; text-align: center; }
    .choosing .right { display: none; }
  }
  @media (max-width: 520px) { dl { padding-left: 18px; } dl > div { grid-template-columns: 1fr; gap: 2px; } .wraps { display: grid; justify-content: stretch; } .way li { width: 10px; height: 14px; } .setup .seg button { padding: 0 8px; } }
  @media (prefers-reduced-motion: reduce) { .in > :global(*), .trying i, .cores .on::after { animation: none; } }
  :global([data-sfw][data-words]) .odd1 b { filter: blur(.5em); }
</style>
