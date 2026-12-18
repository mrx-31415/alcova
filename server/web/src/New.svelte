<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { day, lines, num, time, together } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Match from './Match.svelte'
  import Picture from './Picture.svelte'
  /** What a scan found: looking it up, choosing, and filling it in. */
  type New = Schemas['NewScene']
  type Choice = Schemas['Choice']
  let all = $state<Schemas['NewScenes'] | null>(null), wrong = $state(''), chosen = $state<number[]>([]), words = $state<Record<number, string>>({}), searching = $state<number | null>(null)
  const of = (...states: New['state'][]) => (all?.scenes ?? []).filter(s => states.includes(s.state)), ids = (l: New[]) => l.map(s => s.scene.id)
  const is = (n: number) => (n === 1 ? 'scene' : 'scenes'), all_of = (n: number) => (n === 1 ? 'it' : `all ${num(n)}`)
  let reading = false, again = false
  async function read() {
    // Things can change faster than they are read; then once more is enough.
    if (reading) { again = true; return }
    reading = true
    try { do { again = false; all = await api.get<Schemas['NewScenes']>('/new-scenes') } while (again) } catch (e) { wrong = (e as Error).message } finally { reading = false }
    const here = new Set(of('new', 'ready', 'choice', 'nothing').map(s => s.scene.id))
    chosen = chosen.filter(i => here.has(i))
  }
  $effect(() => { void app.work; void app.revision; untrack(read) })
  async function save(f: () => Promise<unknown>) { wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } }
  const find = (l: number[]) => save(async () => { await api.post('/new-scenes/look-up', { scenes: l }); chosen = [] })
  const add = (l: Choice[], first = false) => save(async () => { await api.post('/new-scenes/add', { scenes: l, first }); chosen = [] })
  const plain = (l: New[]): Choice[] => l.map(s => ({ scene: s.scene.id, people: {} }))
  const leave = (l: number[]) => save(async () => { await api.post('/new-scenes/leave', { scenes: l }); chosen = [] })
  const undo = (run: number, scenes?: number[]) => save(() => api.post(`/runs/${run}/undo`, scenes ? { scenes } : {}))
  const search = (s: New) => save(async () => { searching = s.scene.id; try { await api.post(`/new-scenes/${s.scene.id}/search`, { words: words[s.scene.id] ?? '' }) } finally { searching = null } })
  const set = (new_files: Schemas['NewFiles']) => save(() => api.patch('/settings', { new_files }))
  const toggle = (i: number) => (chosen = chosen.includes(i) ? chosen.filter(x => x !== i) : [...chosen, i])
  const picked = $derived((all?.scenes ?? []).filter(s => chosen.includes(s.scene.id))), toFind = $derived(picked.filter(s => s.askable && ['new', 'nothing'].includes(s.state))), toAdd = $derived(picked.filter(s => ['ready', 'choice'].includes(s.state)))
  const added = (l: New[]) => [...new Set(l.flatMap(s => s.matches.filter(m => m.sure).slice(0, 1)).flatMap(m => m.performers.filter(p => p.state === 'new').map(p => p.name)))]
  const WHAT: Record<string, string> = { used: '', found: ': suggestions', nothing: ': nothing', linked: ': linked' }
  const SCANNED = [['auto', 'Fill in'], ['ask', 'Ask me'], ['no', 'Do nothing']] as const
  const MEANS = { auto: 'Certain matches are filled in right away. The rest waits here.', ask: 'Details are looked up, but nothing is filled in until you say so.', no: 'New files are only listed. You choose when to look them up.' }
</script>
{#snippet tick(s: New)}<button class="ck" role="checkbox" aria-checked={chosen.includes(s.scene.id)} aria-label="Select {s.file}" onclick={() => toggle(s.scene.id)}><Icon name="check" /></button>{/snippet}
{#snippet pic(s: New)}<span class="pic">{#if s.scene.cover}<Picture hash={s.scene.cover} sizes="150px" />{/if}</span>{/snippet}
{#snippet asked(s: New)}{#if s.services.length}<small class="asked">{#each s.services as v (v.name)}<span class={v.state}>{#if v.state === 'used'}<Icon name="check" />{/if}{v.name}{WHAT[v.state]}</span>{/each}</small>{/if}{/snippet}
{#snippet file(s: New)}<a class="nfile" href="#/scene/{s.scene.id}">{@render pic(s)}<div><b class="fn">{s.file}</b><small>{[time(s.scene.duration), lines(s.scene.height)].filter(Boolean).join(' · ')}</small>{#if s.note}<small>{s.note}</small>{/if}{@render asked(s)}{#if !s.askable}<small>Its library doesn't ask other services</small>{/if}</div></a>{/snippet}
{#snippet other(s: New)}{#if s.askable && all?.services}<form class="lookup" onsubmit={e => { e.preventDefault(); search(s) }}><input aria-label="Other words for {s.file}" placeholder="Other words, or a link" bind:value={words[s.scene.id]} required maxlength="300" autocomplete="off" /><button class="do" disabled={searching === s.scene.id}>{searching === s.scene.id ? 'Searching…' : 'Search'}</button></form>{/if}{/snippet}
{#snippet head(title: string, l: New[], help: string, select = true)}<h2>{title} <span class="n">{num(l.length)}</span>{#if select}{@const on = l.every(s => chosen.includes(s.scene.id))}<button class="lnk" onclick={() => (chosen = on ? chosen.filter(i => !ids(l).includes(i)) : [...new Set([...chosen, ...ids(l)])])}>{on ? 'Select none' : 'Select all'}</button>{/if}</h2><p class="mock">{help}</p>{/snippet}
<div class="newp">
  <div class="head"><h1>New scenes</h1>{#if app.me?.administrator}<a class="do tolib" href="#/settings/libraries">Look for new files</a>{/if}</div>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if all}
    {@const raw = of('new')}{@const busy = of('asked', 'adding')}{@const ready = of('ready')}{@const choice = of('choice')}{@const nothing = of('nothing')}{@const done = of('done')}{@const askable = raw.filter(s => s.askable)}
    {#if !all.services}<div class="strip"><span>Alcova can fill in titles, performers and more by asking a database such as StashDB.{app.me?.administrator ? '' : ' Whoever runs this server has to add a key first.'}</span>{#if app.me?.administrator}<a class="do main" href="#/settings/metadata">Add a key</a>{/if}</div>
    {:else if app.me?.administrator}<div class="auto"><b>When a scan finds new files</b><div class="seg" role="group" aria-label="When a scan finds new files">{#each SCANNED as [v, t] (v)}<button aria-pressed={all.new_files === v} onclick={() => set(v)}>{t}</button>{/each}</div><p>{MEANS[all.new_files]}</p></div>{/if}
    {#if all.trouble}<p class="wrong" role="alert">Looking up didn't work: {all.trouble}. {app.me?.administrator ? 'It is tried a few times by itself.' : ''}</p>{/if}
    {#if all.last}{@const l = all.last}<div class="strip" role="status"><span><b>{num(l.scenes)} {is(l.scenes)} filled in</b>{#if l.performers.length}, with {l.performers.length > 5 ? `${num(l.performers.length)} new performers` : 'new: ' + together(l.performers)}{/if}</span><button class="do" onclick={() => undo(l.run)}>Undo all</button></div>{/if}
    {#if busy.length}<section class="npart" aria-live="polite">{@render head('Working on it', busy, 'You can leave this page meanwhile.', false)}{#each busy.slice(0, 5) as s (s.scene.id)}<div class="nw one">{@render file(s)}</div>{/each}{#if busy.length > 5}<p class="mock">And {num(busy.length - 5)} more</p>{/if}</section>{/if}
    {#if raw.length}<section class="npart">{@render head('Not looked up yet', raw, all.services ? 'Find details for all of them, or select some.' : 'These came with a scan.')}
      {#if askable.length && all.services}<div class="nact"><button class="do main" onclick={() => find(ids(askable))}><Icon name="search" />Find details for {all_of(askable.length)}</button></div>{/if}
      {#each raw as s (s.scene.id)}<div class="nw one">{@render tick(s)}{@render file(s)}{#if s.askable && all.services}<button class="do" onclick={() => find([s.scene.id])}>Find details</button>{/if}</div>{/each}</section>{/if}
    {#if ready.length}{@const p = added(ready)}<section class="npart">{@render head('Ready to add', ready, 'Each of these has one certain match.')}
      <div class="nact"><button class="do main" onclick={() => add(plain(ready))}><Icon name="check" />Add details to {all_of(ready.length)}</button>{#if p.length}<span>Also adds {p.length === 1 ? 'a performer' : `${num(p.length)} performers`} you don't have yet: {together(p.length > 8 ? [...p.slice(0, 8), `${p.length - 8} more`] : p)}.</span>{/if}</div>
      {#each ready as s (s.scene.id)}<div class="nw"><div class="nrow">{@render tick(s)}{@render file(s)}</div><div class="cands"><Match m={s.matches.find(m => m.sure)!} label="Add" use={people => add([{ scene: s.scene.id, match: s.matches.find(m => m.sure)!.id, people }])} /></div></div>{/each}</section>{/if}
    {#if choice.length}<section class="npart">{@render head('Which one is it?', choice, "More than one scene could be this file, or the match isn't certain.")}
      {#each choice as s (s.scene.id)}{@const sure = s.matches.filter(m => m.sure)}<div class="nw"><div class="nrow">{@render tick(s)}{@render file(s)}</div><div class="cands">{#each sure.length ? sure.slice(0, 1) : s.matches as m (m.id)}<Match {m} label="Use this" use={people => add([{ scene: s.scene.id, match: m.id, people }])} />{/each}</div>{@render other(s)}<button class="lnk" onclick={() => leave([s.scene.id])}>None of these</button></div>{/each}</section>{/if}
    {#if nothing.length}<section class="npart">{@render head('Nothing found', nothing, 'Neither the file nor its name led anywhere. Try other words, or paste a link.')}
      {#each nothing as s (s.scene.id)}<div class="nw"><div class="nrow">{@render tick(s)}{@render file(s)}</div>{@render other(s)}<button class="lnk" onclick={() => leave([s.scene.id])}>Leave it as it is</button></div>{/each}</section>{/if}
    {#if done.length}<section class="npart">{@render head('Filled in', done, 'These need nothing more. They stay here for a week.', false)}
      {#each done as s (s.scene.id)}<div class="nw one"><a class="nfile" href="#/scene/{s.scene.id}">{@render pic(s)}<div><b>{s.scene.title}</b><small>{[s.scene.studio?.name, day(s.scene.date)].filter(Boolean).join(' · ')}</small><small>{s.scene.performers.map(p => p.name).join(', ')}</small>{#if s.note}<small class="why sure"><Icon name="check" />{s.note}</small>{/if}{@render asked(s)}</div></a>{#if s.run}<button class="do" onclick={() => undo(s.run!, [s.scene.id])}>Undo</button>{/if}</div>{/each}</section>{/if}
    {#if all.more}<p class="mock">{num(all.more)} more come after these.</p>{/if}
    {#if !all.scenes.length}<p class="mock empty1">Nothing new. Scenes a scan finds are listed here, until their details are filled in.</p>{/if}
  {/if}
</div>
{#if chosen.length}<div id="bulk" role="region" aria-label="Selected"><b>{num(chosen.length)} selected</b><div>
  {#if toAdd.length}<button class="do" onclick={() => add(plain(toAdd), true)}>{toAdd.some(s => s.state === 'choice') ? `Use first suggestion${toAdd.length > 1 ? 's' : ''}` : 'Add details'}</button>{/if}
  <button class="do" onclick={() => leave(chosen)}>Leave as {chosen.length === 1 ? 'it is' : 'they are'}</button>
  {#if toFind.length && all?.services}<button class="do main" onclick={() => find(ids(toFind))}><Icon name="search" />Find details</button>{/if}
</div><button class="ex" aria-label="Stop selecting" onclick={() => (chosen = [])}><Icon name="close" /></button></div>{/if}
