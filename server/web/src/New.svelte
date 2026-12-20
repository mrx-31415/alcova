<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { day, lines, num, time, together } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Match from './Match.svelte'
  import Picture from './Picture.svelte'
  import { lengths, names, type Mark } from './lib/review'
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
  // The queue: one scene at a time. After a decision the next one takes its place.
  const queue = $derived(of('choice', 'nothing'))
  let at = $state<number | null>(null), pick = $state<Record<number, number>>({}), pos = 0
  const cur = $derived(queue.find(s => s.scene.id === at) ?? queue[Math.min(pos, queue.length - 1)])
  $effect(() => { const i = queue.findIndex(s => s.scene.id === cur?.scene.id); if (i >= 0) pos = i })
  const label = (s: New) => (s.state === 'nothing' ? 'Nothing found' : s.matches.length > 1 ? `${s.matches.length} possible matches` : 'Not certain')
  const MARK: Record<Mark, [string, string]> = { same: ['check', 'Same'], close: ['minus', 'Close'], other: ['close', 'Different'], unknown: ['', ''] }
  const MEANS = { auto: 'Certain matches are filled in right away. The rest waits here.', ask: 'Details are looked up, but nothing is filled in until you say so.', no: 'New files are only listed. You choose when to look them up.' }
</script>
{#snippet tick(s: New)}<button class="ck" role="checkbox" aria-checked={chosen.includes(s.scene.id)} aria-label="Select {s.file}" onclick={() => toggle(s.scene.id)}><Icon name="check" /></button>{/snippet}
{#snippet pic(s: New)}<span class="pic">{#if s.scene.cover}<Picture hash={s.scene.cover} sizes="150px" />{/if}</span>{/snippet}
{#snippet asked(s: New)}{#if s.services.length}<small class="asked">{#each s.services as v (v.name)}<span class={v.state}>{#if v.state === 'used'}<Icon name="check" />{/if}{v.name}{WHAT[v.state]}</span>{/each}</small>{/if}{/snippet}
{#snippet file(s: New)}<a class="nfile" href="#/scene/{s.scene.id}">{@render pic(s)}<div><b class="fn">{s.file}</b><small>{[time(s.scene.duration), lines(s.scene.height)].filter(Boolean).join(' · ')}</small>{#if s.note}<small>{s.note}</small>{/if}{@render asked(s)}{#if !s.askable}<small>Its library doesn't ask other services</small>{/if}</div></a>{/snippet}
{#snippet other(s: New)}{#if s.askable && all?.services}<form class="lookup" onsubmit={e => { e.preventDefault(); search(s) }}><input aria-label="Other words for {s.file}" placeholder="Other words, or a link" bind:value={words[s.scene.id]} required maxlength="300" autocomplete="off" /><button class="do" disabled={searching === s.scene.id}>{searching === s.scene.id ? 'Searching…' : 'Search'}</button></form>{/if}{/snippet}
{#snippet row(what: string, ours: string, theirs: string, mark: Mark)}<tr><th>{what}</th><td>{ours || '—'}</td><td>{theirs || '—'}</td><td class="rq-{mark}" title={MARK[mark][1]}>{#if MARK[mark][0]}<Icon name={MARK[mark][0]} />{/if}</td></tr>{/snippet}
{#snippet head(title: string, l: New[], help: string, select = true)}<h2>{title} <span class="n">{num(l.length)}</span>{#if select}{@const on = l.every(s => chosen.includes(s.scene.id))}<button class="lnk" onclick={() => (chosen = on ? chosen.filter(i => !ids(l).includes(i)) : [...new Set([...chosen, ...ids(l)])])}>{on ? 'Select none' : 'Select all'}</button>{/if}</h2><p class="mock">{help}</p>{/snippet}
<div class="newp">
  <div class="head"><h1>New scenes</h1>{#if app.me?.administrator}<a class="do tolib" href="#/settings/libraries">Look for new files</a>{/if}</div>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if all}
    {@const raw = of('new')}{@const busy = of('asked', 'adding')}{@const ready = of('ready')}{@const done = of('done')}{@const askable = raw.filter(s => s.askable)}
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
    {#if queue.length && cur}{@const ms = cur.matches}{@const m = ms[Math.min(pick[cur.scene.id] ?? 0, ms.length - 1)]}
      <section class="npart" aria-label="To review">{@render head('To review', queue, 'Several scenes could be these files, a match isn’t certain, or nothing was found.')}
        <div class="rq">
          <ul class="rq-list">{#each queue as s (s.scene.id)}<li class:on={s === cur}>{@render tick(s)}<button class="rq-open" aria-current={s === cur || undefined} onclick={() => (at = s.scene.id)}>{@render pic(s)}<span><b class="fn">{s.file}</b><small class="rq-state" class:none={s.state === 'nothing'}>{label(s)}</small></span></button></li>{/each}</ul>
          <div class="nw rq-one" role="region" aria-label="Review {cur.file}">
            <div class="nrow">{@render file(cur)}</div>
            {#if m}
              {#if ms.length > 1}<div class="seg small rq-pick" role="group" aria-label="Possible matches">{#each ms as x, i (x.id)}<button aria-pressed={x === m} onclick={() => (pick[cur.scene.id] = i)}>{x.title ?? 'Untitled'}{x.date ? ` (${x.date.slice(0, 4)})` : ''}</button>{/each}</div>{/if}
              {@const len = lengths(cur.scene.duration, m.duration)}
              <table class="rq-cmp"><tbody>
                {@render row('Title', cur.file, m.title ?? '', names(cur.file, m.title))}
                {@render row('Length', time(cur.scene.duration), [time(m.duration), len.note && `(${len.note})`].filter(Boolean).join(' '), len.mark)}
                {@render row('Studio', cur.scene.studio?.name ?? '', m.studio ?? '', 'unknown')}
                {@render row('Date', day(cur.scene.date), day(m.date), 'unknown')}
                {@render row('Performers', cur.scene.performers.map(p => p.name).join(', '), m.performers.map(p => p.name).join(', '), 'unknown')}
              </tbody></table>
              <div class="cands"><Match {m} label="Use this" use={people => add([{ scene: cur.scene.id, match: m.id, people }])} /></div>
              <div class="rq-do">{#if ms.length > 1}<button class="do" onclick={() => (pick[cur.scene.id] = (ms.indexOf(m) + 1) % ms.length)}>Not this one</button>{/if}<button class="lnk" onclick={() => leave([cur.scene.id])}>None of these</button></div>
            {:else}<p class="mock">Neither the file nor its name led anywhere. Try other words, or paste a link.</p>{/if}
            {@render other(cur)}
            {#if !m}<button class="lnk" onclick={() => leave([cur.scene.id])}>Leave it as it is</button>{/if}
          </div>
        </div>
      </section>{/if}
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

<style>
  .rq { display: grid; grid-template-columns: minmax(220px, 300px) 1fr; gap: 16px; align-items: start; }
  .rq-list { display: grid; gap: 4px; position: sticky; top: 90px; max-height: calc(100vh - 110px); overflow-y: auto; }
  .rq-list li { display: flex; align-items: center; gap: 4px; padding-left: 6px; border-radius: 12px; }
  .rq-list .pic { width: 64px; height: 36px; }
  .rq-list li.on { background: var(--up); }
  .rq-open { min-width: 0; flex: 1; display: grid; grid-template-columns: 64px minmax(0, 1fr); gap: 10px; align-items: center; padding: 6px; text-align: left; border-radius: 12px; }
  .rq-list .fn { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; }
  .rq-state { color: var(--accent); font-size: 12.5px; font-weight: 600; }
  .rq-state.none { color: var(--dim); }
  .rq-one { display: grid; gap: 12px; }
  .rq-pick { flex-wrap: wrap; }
  .rq-cmp { width: 100%; border-collapse: collapse; font-size: 14.5px; }
  .rq-cmp th { overflow-wrap: normal !important; text-align: left; color: var(--dim); font-weight: 550; width: 22%; }
  .rq-cmp :is(th, td) { padding: 7px 6px; border-top: 1px solid var(--line); vertical-align: top; overflow-wrap: anywhere; }
  .rq-cmp td:last-child { width: 30px; text-align: center; }
  .rq-cmp :global(svg) { width: 17px; height: 17px; stroke-width: 2.4; }
  .rq-same { color: #8fdfb0; } .rq-close { color: #f3d58a; } .rq-other { color: #ffb4a0; }
  .rq-do { display: flex; gap: 14px; align-items: center; flex-wrap: wrap; }
  @media (max-width: 760px) {
    .rq { grid-template-columns: 1fr; }
    .rq-pick { display: grid; }
    .rq-pick button { white-space: normal; }
    .rq-cmp { font-size: 13.5px; }
    .rq-cmp th { width: 26%; }
    .rq-list { position: static; grid-auto-flow: column; grid-auto-columns: minmax(240px, 80%); padding-bottom: 4px; overflow-x: auto; max-height: none; }
  }
</style>
