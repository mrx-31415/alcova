<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { day, lines, num, time, together } from './lib/format'
  import { app } from './lib/state.svelte'
  import { demo } from './lib/demo.svelte'
  import { startHelp, tried } from './lib/tour.svelte'
  import Icon from './Icon.svelte'
  import Help from './Help.svelte'
  import Match from './Match.svelte'
  import Picture from './Picture.svelte'
  /** What a scan found: looking it up, choosing, and filling it in. */
  type New = Schemas['NewScene']
  type Choice = Schemas['Choice']
  let got = $state<Schemas['NewScenes'] | null>(null), wrong = $state(''), chosen = $state<number[]>([]), words = $state<Record<number, string>>({}), searching = $state<number | null>(null)
  // Help shows an example in place of what is there.
  const all = $derived(demo.matching?.all ?? got)
  const of = (...states: New['state'][]) => (all?.scenes ?? []).filter(s => states.includes(s.state)), ids = (l: New[]) => l.map(s => s.scene.id)
  const is = (n: number) => (n === 1 ? 'scene' : 'scenes'), all_of = (n: number) => (n === 1 ? 'it' : `all ${num(n)}`)
  let reading = false, again = false
  async function read() {
    // Things can change faster than they are read; then once more is enough.
    if (reading) { again = true; return }
    reading = true
    try { do { again = false; got = await api.get<Schemas['NewScenes']>('/new-scenes') } while (again) } catch (e) { wrong = (e as Error).message } finally { reading = false }
    const here = new Set(of('new', 'ready', 'choice', 'nothing').map(s => s.scene.id))
    chosen = chosen.filter(i => here.has(i))
  }
  $effect(() => { void app.work; void app.revision; untrack(read) })
  async function save(f: () => Promise<unknown>) { wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } }
  const find = (l: number[]) => save(async () => { await api.post('/new-scenes/look-up', { scenes: l }); chosen = [] })
  const add = (l: Choice[], first = false) => demo.matching ? tried() : save(async () => { await api.post('/new-scenes/add', { scenes: l, first }); chosen = [] })
  const plain = (l: New[]): Choice[] => l.map(s => ({ scene: s.scene.id, people: {} }))
  const leave = (l: number[]) => save(async () => { await api.post('/new-scenes/leave', { scenes: l }); chosen = [] })
  const undo = (run: number, scenes?: number[]) => demo.matching ? undefined : save(() => api.post(`/runs/${run}/undo`, scenes ? { scenes } : {}))
  const search = (s: New) => demo.matching ? tried() : save(async () => { searching = s.scene.id; try { await api.post(`/new-scenes/${s.scene.id}/search`, { words: words[s.scene.id] ?? '' }) } finally { searching = null } })
  const set = (new_files: Schemas['NewFiles']) => save(() => api.patch('/settings', { new_files }))
  const toggle = (i: number) => (chosen = chosen.includes(i) ? chosen.filter(x => x !== i) : [...chosen, i])
  const picked = $derived((all?.scenes ?? []).filter(s => chosen.includes(s.scene.id))), toFind = $derived(picked.filter(s => s.askable && ['new', 'nothing'].includes(s.state))), toAdd = $derived(picked.filter(s => ['ready', 'choice'].includes(s.state)))
  const added = (l: New[]) => [...new Set(l.flatMap(s => s.matches.filter(m => m.sure).slice(0, 1)).flatMap(m => m.performers.filter(p => p.state === 'new').map(p => p.name)))]
  const WHAT: Record<string, string> = { used: '', found: ': suggestions', nothing: ': nothing', linked: ': linked' }
  const SCANNED = [['auto', 'Fill in'], ['ask', 'Ask me'], ['no', 'Do nothing']] as const
  // One scene at a time. Skipped ones go to the back of the line.
  const queue = $derived(of('choice', 'nothing'))
  let at = $state<number | null>(null), later = $state<number[]>([]), pick = $state<Record<number, number>>({}), own = $state<number | null>(null)
  const order = $derived([...queue.filter(s => !later.includes(s.scene.id)), ...later.map(i => queue.find(s => s.scene.id === i)).filter((s): s is New => !!s)])
  const cur = $derived(order.find(s => s.scene.id === at) ?? order[0])
  const skip = () => { const i = cur.scene.id; later = [...later.filter(x => x !== i), i]; at = null; own = null }
  const go = (i: number) => { at = i; own = null }
  const MEANS = { auto: 'Certain matches are filled in right away. The rest waits here.', ask: 'Details are looked up, but nothing is filled in until you say so.', no: 'New files are only listed. You choose when to look them up.' }
</script>
{#snippet tick(s: New)}<button class="ck" role="checkbox" aria-checked={chosen.includes(s.scene.id)} aria-label="Select {s.file}" onclick={() => toggle(s.scene.id)}><Icon name="check" /></button>{/snippet}
{#snippet pic(s: New)}<span class="pic">{#if s.scene.cover}<Picture hash={s.scene.cover} sizes="150px" />{/if}</span>{/snippet}
{#snippet asked(s: New)}{#if s.services.length}<small class="asked">{#each s.services as v (v.name)}<span class={v.state}>{#if v.state === 'used'}<Icon name="check" />{/if}{v.name}{WHAT[v.state]}</span>{/each}</small>{/if}{/snippet}
{#snippet file(s: New)}<a class="nfile" href="#/scene/{s.scene.id}">{@render pic(s)}<div><b class="fn">{s.file}</b><small>{[time(s.scene.duration), lines(s.scene.height)].filter(Boolean).join(' · ')}</small>{#if s.note}<small>{s.note}</small>{/if}{@render asked(s)}{#if !s.askable}<small>Its library doesn't ask other services</small>{/if}</div></a>{/snippet}
{#snippet other(s: New)}{#if s.askable && all?.services}<form class="lookup" onsubmit={e => { e.preventDefault(); search(s) }}><input aria-label="Other words for {s.file}" placeholder="Other words, or a link" bind:value={words[s.scene.id]} required maxlength="300" autocomplete="off" /><button class="do" disabled={searching === s.scene.id}>{searching === s.scene.id ? 'Searching…' : 'Search'}</button></form>{/if}{/snippet}
{#snippet head(title: string, l: New[], help: string, select = true)}<h2>{title} <span class="n">{num(l.length)}</span>{#if select}{@const on = l.every(s => chosen.includes(s.scene.id))}<button class="lnk" onclick={() => (chosen = on ? chosen.filter(i => !ids(l).includes(i)) : [...new Set([...chosen, ...ids(l)])])}>{on ? 'Select none' : 'Select all'}</button>{/if}</h2><p class="mock">{help}</p>{/snippet}
<div class="newp">
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if all}
    {@const raw = of('new')}{@const busy = of('asked', 'adding')}{@const ready = of('ready')}{@const done = of('done')}{@const askable = raw.filter(s => s.askable)}
    {#if !all.services}<div class="strip"><span>Alcova can fill in titles, performers and more by asking a database such as StashDB.{app.me?.administrator ? '' : ' Whoever runs this server has to add a key first.'}</span>{#if app.me?.administrator}<a class="do main" href="#/settings/metadata">Add a key</a>{/if}</div>
    {/if}
    {#if all.trouble}<p class="wrong" role="alert">Looking up didn't work: {all.trouble}. {app.me?.administrator ? 'It is tried a few times by itself.' : ''}</p>{/if}
    {#if all.last}{@const l = all.last}<div class="strip" role="status"><span><b>{num(l.scenes)} {is(l.scenes)} filled in</b>{#if l.performers.length}, with {l.performers.length > 5 ? `${num(l.performers.length)} new performers` : 'new: ' + together(l.performers)}{/if}</span><button class="do" onclick={() => undo(l.run)}>Undo all</button></div>{/if}
    {#if queue.length && cur}{@const ms = cur.matches}{@const k = Math.min(demo.matching?.pick ?? pick[cur.scene.id] ?? 0, Math.max(ms.length - 1, 0))}{@const m = ms[k]}
      {#if m}<Help of="matching" title="Alcova isn't sure about this one" says="Want a quick look at how to choose? It takes half a minute." />{/if}
      <section class="npart iti" aria-label="Is this it?">
        <h2>{m ? 'Is this it?' : 'Nothing found'} <span class="n">{num(order.indexOf(cur) + 1)} of {num(order.length)}</span>{#if m}<button class="help6" aria-label="Help with choosing a match" title="Help with choosing a match" onclick={() => startHelp('matching')}>?</button>{/if}</h2>
        <div class="nw iti-one" role="region" aria-label="Review {cur.file}">
          <p class="iti-l">Your file</p>
          <div class="nrow">{@render file(cur)}</div>
          {#if m}
            <p class="iti-l">{ms.length > 1 ? `Is it this one? Match ${k + 1} of ${ms.length}` : 'Is it this one?'}</p>
            <div class="cands">{#key m.id}<Match {m} length={cur.scene.duration} picture={demo.matching?.pictures[m.id]} label="Yes, use it" use={people => add([{ scene: cur.scene.id, match: m.id, people }])} />{/key}</div>
            <div class="iti-do">
              {#if ms.length > 1}<button class="do" onclick={() => { if (demo.matching) demo.matching.pick = (k + 1) % ms.length; else pick[cur.scene.id] = (k + 1) % ms.length }}>Show the other match{ms.length > 2 ? 'es' : ''}</button>{/if}
              <button class="do" aria-expanded={own === cur.scene.id} onclick={() => { if (demo.matching) demo.matching.own = !demo.matching.own; else own = own === cur.scene.id ? null : cur.scene.id }}>No, search myself</button>
              <button class="do" onclick={skip}>Skip for now</button>
            </div>
            {#if demo.matching ? demo.matching.own : own === cur.scene.id}{@render other(cur)}{/if}
          {:else}
            <p class="mock">Neither the file nor its name led anywhere. Try other words, or paste a link.</p>
            {@render other(cur)}
            <div class="iti-do"><button class="do" onclick={skip}>Skip for now</button></div>
          {/if}
          <button class="lnk iti-keep" onclick={() => leave([cur.scene.id])}>Keep it without details</button>
        </div>
        {#if order.length > 1}<details class="iti-all"><summary>All {num(order.length)} waiting</summary><ul>{#each order as s (s.scene.id)}<li><button class="lnk" aria-current={s === cur || undefined} onclick={() => go(s.scene.id)}>{s.file}</button> <small>{s.state === 'nothing' ? 'nothing found' : s.matches.length > 1 ? `${s.matches.length} matches` : 'not certain'}</small></li>{/each}</ul></details>{/if}
      </section>{/if}
    {#if busy.length}<section class="npart" aria-live="polite">{@render head('Working on it', busy, 'You can leave this page meanwhile.', false)}{#each busy.slice(0, 5) as s (s.scene.id)}<div class="nw one">{@render file(s)}</div>{/each}{#if busy.length > 5}<p class="mock">And {num(busy.length - 5)} more</p>{/if}</section>{/if}
    {#if raw.length}<section class="npart">{@render head('Not looked up yet', raw, all.services ? 'Find details for all of them, or select some.' : 'These came with a scan.')}
      {#if askable.length && all.services}<div class="nact"><button class="do main" onclick={() => find(ids(askable))}><Icon name="search" />Find details for {all_of(askable.length)}</button></div>{/if}
      {#each raw as s (s.scene.id)}<div class="nw one">{@render tick(s)}{@render file(s)}{#if s.askable && all.services}<button class="do" onclick={() => find([s.scene.id])}>Find details</button>{/if}</div>{/each}</section>{/if}
    {#if ready.length}{@const p = added(ready)}<section class="npart">{@render head('Ready to add', ready, 'Each of these has one certain match.')}
      <div class="nact"><button class="do main" onclick={() => add(plain(ready))}><Icon name="check" />Add details to {all_of(ready.length)}</button>{#if p.length}<span>Also adds {p.length === 1 ? 'a performer' : `${num(p.length)} performers`} you don't have yet: {together(p.length > 8 ? [...p.slice(0, 8), `${p.length - 8} more`] : p)}.</span>{/if}</div>
      {#each ready as s (s.scene.id)}<div class="nw"><div class="nrow">{@render tick(s)}{@render file(s)}</div><div class="cands"><Match m={s.matches.find(m => m.sure)!} length={s.scene.duration} label="Add" use={people => add([{ scene: s.scene.id, match: s.matches.find(m => m.sure)!.id, people }])} /></div></div>{/each}</section>{/if}
    {#if done.length}<section class="npart">{@render head('Filled in', done, 'These need nothing more. They stay here for a week.', false)}
      {#each done as s (s.scene.id)}<div class="nw one"><a class="nfile" href="#/scene/{s.scene.id}">{@render pic(s)}<div><b>{s.scene.title}</b><small>{[s.scene.studio?.name, day(s.scene.date)].filter(Boolean).join(' · ')}</small><small>{s.scene.performers.map(p => p.name).join(', ')}</small>{#if s.note}<small class="why sure"><Icon name="check" />{s.note}</small>{/if}{@render asked(s)}</div></a>{#if s.run}<button class="do" onclick={() => undo(s.run!, [s.scene.id])}>Undo</button>{/if}</div>{/each}</section>{/if}
    {#if all.services && app.me?.administrator}<div class="auto"><b>When a scan finds new files</b><div class="seg" role="group" aria-label="When a scan finds new files">{#each SCANNED as [v, t] (v)}<button aria-pressed={all.new_files === v} onclick={() => set(v)}>{t}</button>{/each}</div><p>{MEANS[all.new_files]}</p></div>{/if}
    {#if all.more}<p class="mock">{num(all.more)} more come after these.</p>{/if}
    {#if !all.scenes.length}<p class="mock empty1">Nothing new. Scenes a scan finds are listed here, until their details are filled in.</p>{/if}
  {/if}
</div>
{#if chosen.length}<div id="bulk" role="region" aria-label="Selected"><b>{num(chosen.length)} selected</b><div>
  {#if toAdd.length}<button class="do" onclick={() => add(plain(toAdd), true)}>{toAdd.some(s => s.state === 'choice') ? `Use first suggestion${toAdd.length > 1 ? 's' : ''}` : 'Add details'}</button>{/if}
  <button class="do" onclick={() => leave(chosen)}>Leave as {chosen.length === 1 ? 'it is' : 'they are'}</button>
  {#if toFind.length && all?.services}<button class="do main" onclick={() => find(ids(toFind))}><Icon name="search" />Find details</button>{/if}
</div><button class="ex" aria-label="Stop selecting" onclick={() => (chosen = [])}><Icon name="close" /></button></div>{/if}

<style>
  .iti-one { display: grid; gap: 10px; }
  .iti-l { margin: 4px 0 -4px; color: var(--dim); font-size: 13px; font-weight: 600; letter-spacing: .02em; }
  .iti-do { display: flex; gap: 10px; flex-wrap: wrap; }
  .iti-keep { justify-self: start; }
  .iti-all { margin-top: 10px; color: var(--dim); }
  .iti-all summary { cursor: pointer; padding: 6px 0; }
  .iti-all ul { display: grid; gap: 6px; margin-top: 6px; }
  .iti-all [aria-current] { font-weight: 700; text-decoration: underline; }
  @media (max-width: 760px) { .iti-do > * { flex: 1 1 100%; } }
</style>
