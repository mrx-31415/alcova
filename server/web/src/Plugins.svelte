<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, num } from './lib/format'
  import { called, KINDS, may, more as extra, old, update, hasProgram } from './lib/plugins'
  import { body, people, SORTS } from './lib/people.svelte'
  import { app } from './lib/state.svelte'
  import PluginCant from './PluginCant.svelte'
  import PluginLabels from './PluginLabels.svelte'
  import PluginTrial from './PluginTrial.svelte'
  import PluginTraining from './PluginTraining.svelte'
  /** The plugins on this server: what each may do and what it made, newer versions, and more of them from the sources the server names. */
  type Plugin = Schemas['Plugin']
  type Offered = Schemas['Offered']
  let all = $state<Plugin[] | null>(null), wrong = $state(''), note = $state(''), busy = $state(false), sure = $state('')
  const read = async () => { [all, machines] = await Promise.all([api.get<Plugin[]>('/plugins'), api.get<Schemas['Worker'][]>('/workers')]) }
  async function save(f: () => Promise<unknown>, done = '') { wrong = note = ''; busy = true; try { await f(); if (done) note = done } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  read().catch(e => (wrong = (e as Error).message))
  const put = (id: string, change: Schemas['Change'], done = '') => save(async () => { const p = await api.put<Plugin>('/plugins/' + id, change); open[id] = true; all = all!.map(x => (x.id === id ? p : x))
    // Settings that need a plugin show or hide with it.
    if (change.on != null && app.me) { const m = await api.get<Schemas['Me']>('/me'); app.me.made_by = m.made_by; app.me.screens = m.screens } }, done)
  const more = (p: Plugin) => extra(p.asks, p.granted)

  // Where they come from. The page shows what was read last, and never waits for a source.
  let from = $state<Schemas['PluginSources'] | null>(null), looking = $state(false), getting = $state('')
  async function look() { looking = true; note = ''; try { from = await api.post<Schemas['PluginSources']>('/plugin-sources/look', {}) } catch (e) { wrong = (e as Error).message } finally { looking = false } }
  api.get<Schemas['PluginSources']>('/plugin-sources').then(s => { from = s; if (s.sources.some(x => old(x))) look() }, () => {})
  const looked = $derived(Math.min(...(from?.sources ?? []).map(s => s.read_at ?? 0)))
  const newer = $derived((all ?? []).filter(p => update(from, p.id)).length)
  const others = $derived((from?.sources ?? []).flatMap(s => s.plugins.filter(p => !all?.some(a => a.id === p.id)).map(p => ({ ...p, source: s.address, from: s.built_in ? '' : s.name ?? s.address }))))
  const recalled = (p: Plugin) => from?.sources.flatMap(s => s.plugins).find(l => l.id === p.id && l.withdrawn != null)?.withdrawn
  async function get(p: Offered & { source: string }, allow = false) {
    getting = p.id
    await save(async () => {
      const had = all?.find(x => x.id === p.id)
      const now = await api.post<Plugin>(`/plugins/${p.id}/install`, { source: p.source, version: p.version, allow })
      if (!had || now.state !== 'on') open[p.id] = true
      await again()
      note = had ? `${now.name} is ${now.version} now${now.state === 'on' ? ', and still on' : ''}.` : `${now.name} is installed. Look at what it asks for, then turn it on.`
    }); getting = ''
  }
  const again = async () => { const [, s] = await Promise.all([read(), api.get<Schemas['PluginSources']>('/plugin-sources')]); from = s }
  const back = (p: Plugin) => save(async () => { const now = await api.post<Plugin>(`/plugins/${p.id}/back`, {}); await again(); note = `${now.name} is back at ${now.version}.` })
  const uninstall = (p: Plugin) => save(async () => {
    if (p.state === 'on') await api.put('/plugins/' + p.id, { on: false })
    await api.delete('/plugins/' + p.id); sure = ''; await again(); note = `${p.name ?? p.id} is uninstalled.`
    if (app.me) { const m = await api.get<Schemas['Me']>('/me'); app.me.made_by = m.made_by; app.me.screens = m.screens }
  })
  const sortName = (s?: string | null) => SORTS.find(([k]) => k === s)?.[1] ?? 'Scenes'
  function chosen(p: Plugin) {
    const q = p.selection.query as Record<string, unknown>, set = Object.entries(q).filter(([k, v]) => !['sort', 'desc', 'q'].includes(k) && v != null && v !== false && !(Array.isArray(v) && !v.length))
    return `${q.q ? `Named like “${q.q}”, ` : ''}${set.length ? `${set.length} ${set.length === 1 ? 'filter' : 'filters'}, ` : 'Everyone with a photo, '}by ${sortName(q.sort as string).toLowerCase()}${q.desc ? ', reversed' : ''}`
  }
  const KEEPS: Record<Schemas['Keep'], [string, string]> = { ask: ['Ask me', 'They wait in the scene until someone adds them'], sure: ['Add what it is sure of', 'The rest waits in the scene. What was added can be undone under Changes'], all: ['Add everything', 'What was added can be undone under Changes'] }
  const FRESH = [['covers', 'covers'], ['photos', 'photos of performers']] as const
  const PLACES: Record<Schemas['Place'], [string, string]> = { here: ['Here', 'On this server'], away: ['Elsewhere', 'Only on the worker machines picked below. Jobs wait while none is on'], either: ['Either', 'On the worker machines picked below while one is on, here otherwise'] }
  let machines = $state<Schemas['Worker'][]>([])
  const pick = (p: Plugin, id: number, on: boolean) => put(p.id, { workers: on ? [...p.workers, id] : p.workers.filter(w => w !== id) })
  /** Which are open, once someone said. Until then those that need something, the one in the address, or the only one. */
  const open = $state<Record<string, boolean>>({})
  const shows = (p: Plugin) => open[p.id] ?? (!!p.problem || p.state === 'waiting' || all?.length === 1)
  // One of its settings is `id.setting` in the address.
  $effect(() => { if (app.path[1] === 'plugins' && app.path[2]) open[app.path[2].split('.')[0]] = true })
  const settings = (p: Plugin) => Object.entries(p.settings as Record<string, unknown>)
</script>
{#snippet allows(p: Plugin)}{#each may(p.asks!) as m (m)}<small class:new1={more(p).includes(m)}>{m}</small>{/each}{/snippet}
{#snippet tile(name: string)}<i class="ptile" aria-hidden="true">{name.trim()[0]?.toUpperCase()}</i>{/snippet}
<div class="ptop"><h2>Plugins</h2>
  {#if from?.sources.length}<span aria-live="polite">{looking ? 'Looking for updates' : newer ? `${newer} ${newer === 1 ? 'update' : 'updates'}` : looked ? `${all?.length ? 'Up to date, looked' : 'Looked'} ${ago(looked)}` : ''}</span><button class="do" id="s-updates" disabled={looking} onclick={look}>Check for updates</button>{/if}</div>
<p class="scope">For everyone on this server</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if all}
  {#if !all.length}<div class="sets"><div class="set1 tall"><div><h3>No plugins yet</h3><p>{others.length ? 'Pick one below. It stays off until you turn it on.' : 'Name a source below to pick from its plugins, or put a plugin’s folder in the plugins folder of the server’s data.'}</p></div></div></div>{/if}
  {#each all as p (p.id)}{@const up = update(from, p.id)}{@const bad = recalled(p)}
    <section class="sets plugin1" class:on={p.state === 'on'} id="s-{p.id}" data-plugin={p.id}>
      <h3><button class="phead" aria-expanded={shows(p)} data-main={p.state === 'on' || p.problem ? '' : undefined} onclick={() => (open[p.id] = !shows(p))}>
        {@render tile(p.name ?? p.id)}<span><b>{p.name ?? p.id}{#if p.version}<small>{p.version}</small>{/if}</b><small>{p.problem ? 'It can’t be used as it is' : p.state === 'waiting' ? 'This version asks for more than you allowed' : p.asks!.adds.map(a => KINDS[a] ?? a).join('. ')}</small></span>
        <i class="pstate {p.problem ? 'bad' : p.state}">{p.problem ? 'Problem' : p.state === 'on' ? 'On' : p.state === 'waiting' ? 'Needs your OK' : 'Off'}</i></button></h3>
      {#if bad != null}<div class="pnews" role="note"><p><b>This version was withdrawn</b>{#if bad}<small>{bad}</small>{/if}<small>{p.state === 'on' ? 'It runs until you turn it off or update it.' : 'It is off.'}</small></p>{#if p.state === 'on'}<button class="do" disabled={busy} onclick={() => put(p.id, { on: false })}>Turn off</button>{/if}</div>{/if}
      {#if p.cant}<PluginCant plugin={p.id} name={p.name ?? p.id} cant={p.cant} stays={p.asks?.adds.includes('recommendations')} after={read} />{/if}
      {#if up}{@const wants = p.state === 'on' ? extra(up.asks, p.granted) : []}<div class="pnews">
        <p><b>{up.name} {up.version} is here</b>{#if up.changes}<small>{up.changes}</small>{/if}{#if wants.length}<small class="new1">It asks for more: {wants.join('. ')}</small>{/if}</p>
        <button class="do main" disabled={busy} onclick={() => get(up, !!wants.length)}>{getting === p.id ? 'Updating' : wants.length ? 'Allow and update' : 'Update'}</button></div>{/if}
      {#if shows(p)}
        {#if p.problem}<p class="wrong">{p.problem}</p>{/if}
        {#if p.asks}
          {#if p.state !== 'on'}<div class="lines"><div class="wrap1"><span><b>Turning it on allows it to</b>{@render allows(p)}</span>
            <button class="do main" data-main disabled={busy} onclick={() => put(p.id, { on: true }, p.asks!.adds.includes('portrait-clip') ? 'On. It starts with the first performers by itself.' : p.asks!.adds.includes('screens') ? 'On. Its page is in the menu.' : p.asks!.adds.includes('api') && !hasProgram(p) ? 'On. Its requests are listed on the API page.' : p.asks!.adds.includes('recommendations') ? 'On. Each person can ask for lists on its page in the menu.' : 'On. Start it on the page of a scene, in its own tab.')}>{p.state === 'waiting' ? 'Allow the new version' : 'Allow and turn on'}</button></div></div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('moments')}<p class="kept">To use it, open a scene and go to its {p.name} tab below the video.</p>{/if}
          {#if p.asks.adds.includes('moments')}<div class="lines">
            <div id="s-{p.id}..new"><span><b>Run on new scenes by itself</b><small>Scenes that are added from now on, after everything else there is to do</small></span><button class="flip" role="switch" aria-checked={p.scans.new_scenes} aria-label="Run on new scenes by itself" disabled={busy} onclick={() => put(p.id, { scans: { ...p.scans, new_scenes: !p.scans.new_scenes } })}><i></i></button></div>
            <div id="s-{p.id}..keep"><span><b>Moments and tags it finds</b><small>{KEEPS[p.scans.keep][1]}</small></span><label class="fld pick1"><select aria-label="Moments and tags it finds" value={p.scans.keep} onchange={e => put(p.id, { scans: { ...p.scans, keep: e.currentTarget.value as Schemas['Keep'] } })}>{#each Object.entries(KEEPS) as [k, [name]] (k)}<option value={k}>{name}</option>{/each}</select></label></div>
            <div id="s-{p.id}..many"><span><b>Run on many scenes</b><small>Choose them with Select on the <a href="#/scenes">Scenes</a> page, or press Run {p.name} on a studio or collection</small></span></div></div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('training')}<PluginTraining plugin={p} {busy} />{/if}
          {#if p.state === 'on' && p.trial}<PluginTrial plugin={p} {busy} use={async s => { await put(p.id, { settings: s as never }); const bad = wrong; wrong = ''; return bad }} />{/if}
          {#if settings(p).length}<div class="lines">{#each settings(p) as [k, v] (k)}<div id="s-{p.id}.{k}"><span><b>{called(k)}</b>{#if p.help[k]}<small>{p.help[k]}</small>{/if}</span>
            {#if typeof v === 'boolean'}<button class="flip" role="switch" aria-checked={v} aria-label={called(k)} onclick={() => put(p.id, { settings: { [k]: !v } as never })}><i></i></button>
            {:else if p.choices?.[k]}<label class="fld pick1"><select aria-label={called(k)} value={v as string} onchange={e => put(p.id, { settings: { [k]: e.currentTarget.value } as never })}>{#each p.choices[k] as c (c)}<option>{c}</option>{/each}</select></label>
            {:else}<label class="fld"><input type={typeof v === 'number' ? 'number' : 'text'} aria-label={called(k)} value={v as string} onchange={e => put(p.id, { settings: { [k]: typeof v === 'number' ? +e.currentTarget.value : e.currentTarget.value } as never })} /></label>{/if}</div>{/each}</div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('better-picture')}<div class="lines"><div id="s-{p.id}..small"><span><b>Small photos and covers</b><small>Make many sharper at once, compare them, and go back to an original. A single one is made from its performer’s or scene’s Edit window, and a selection in the lists</small></span><a class="do" href="#/results/sharper">Open</a></div>
            {#each FRESH as [k, what] (k)}<div id="s-{p.id}..{k}"><span><b>New {what}</b><small>Those that are added or changed from now on, after everything else there is to do</small></span><label class="fld pick1"><select aria-label="New {what}" value={p.selection[k] ?? 'no'} disabled={busy} onchange={e => put(p.id, { selection: { ...p.selection, [k]: e.currentTarget.value as Schemas['Fresh'] } })}><option value="no">Leave as they are</option><option value="small">Improve small ones</option><option value="all">Improve all</option></select></label></div>{/each}</div>{/if}
          {#if p.asks.adds.includes('portrait-clip')}<div class="lines"><div class="wrap1" id="s-{p.id}..who"><span><b>For which performers</b><small>{chosen(p)}{p.selection.limit ? `, at most ${num(p.selection.limit)}` : ''}</small></span>
            <button class="do" disabled={busy} title="Filter and sort the performers list first" onclick={() => put(p.id, { selection: { ...p.selection, query: { ...body(), photo: true } } }, 'It uses the performers list as it is now')}>Use the list as it is now</button></div>
            <div id="s-{p.id}..most"><span><b>At most</b><small>None is all of them</small></span><label class="fld"><input type="number" min="1" aria-label="At most this many performers" value={p.selection.limit ?? ''} onchange={e => put(p.id, { selection: { ...p.selection, limit: e.currentTarget.value ? +e.currentTarget.value : null } })} /></label></div></div>{/if}
          {#if !p.asks.adds.includes('recommendations') && hasProgram(p)}<div class="lines"><div class="wrap1" id="s-{p.id}..where"><span><b>Where it runs</b><small>{PLACES[p.place][1]}</small>{#if p.runtime && p.place !== 'away'}<small>It needs {called(p.runtime.replace('-', ' '))} on this server. A worker machine sets that up by itself</small>{/if}</span>
            <div class="seg" role="group" aria-label="Where it runs">{#each Object.entries(PLACES) as [k, [label]] (k)}<button aria-pressed={p.place === k} disabled={busy} onclick={() => put(p.id, { place: k as Schemas['Place'] })}>{label}</button>{/each}</div></div>
            {#if p.place !== 'here'}
              {#each machines as w (w.id)}<div><span><b>{w.name}</b><small>{w.asleep ? `${w.waking ?? 'Asleep or off'}, seen ${ago(w.seen_at!)}` : w.job ? 'Working on a job' : w.seen_at ? `Asked for work ${ago(w.seen_at)}` : 'Not seen yet'}</small></span><button class="flip" role="switch" aria-checked={p.workers.includes(w.id)} aria-label={`Use ${w.name}`} disabled={busy} onclick={() => pick(p, w.id, !p.workers.includes(w.id))}><i></i></button></div>
              {:else}<div><span><b>No worker machines yet</b><small><a href="#/settings/work">Add one under Background work</a></small></span></div>{/each}
            {/if}
          </div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('moments')}<PluginLabels id={p.id} />{/if}
          {#if p.state === 'on'}<details class="pmay" id="s-{p.id}..may" open={app.path[2] === p.id + '..may'}><summary>What it may do</summary><div class="may">{@render allows(p)}</div></details>{/if}
        {/if}
        <div class="buttons">
          {#if p.media || p.store_bytes}<span>{[p.media ? `Made ${num(p.media)}, ${bytes(p.media_bytes)}` : '', p.store_bytes ? `Keeps ${bytes(p.store_bytes)} of its own` : ''].filter(Boolean).join('. ')}</span>{/if}
          {#if p.state === 'on'}<button class="do" disabled={busy} onclick={() => put(p.id, { on: false })}>Turn off</button>{/if}
          {#if p.media && !p.asks?.adds.includes('better-picture')}<button class="do" disabled={busy} onclick={() => save(async () => { await api.delete(`/plugins/${p.id}/media`); await read() }, 'Deleted. It makes them again while it is on.')}>Free {bytes(p.media_bytes)}</button>{/if}
          {#if p.before}<button class="do" disabled={busy} onclick={() => back(p)}>Go back to {p.before}</button>{/if}
          {#if sure !== p.id}<button class="do" disabled={busy} onclick={() => (sure = p.id)}>Uninstall</button>{/if}
        </div>
        {#if sure === p.id}<div class="pnews" role="alertdialog" aria-label="Uninstall {p.name ?? p.id}"><p><b>Uninstall {p.name ?? p.id}?</b><small>{[p.media ? p.asks?.adds.includes('better-picture') ? 'The way back to the originals' : `The ${num(p.media)} portraits it made` : '', p.store_bytes ? 'What it keeps' : '', 'Its program and settings'].filter(Boolean).join(', ').replace(/, ([^,]*)$/, (_, x) => ` and ${x[0].toLowerCase()}${x.slice(1)}`)} go with it. {p.asks?.adds.includes('moments') ? 'Moments you added stay.' : p.asks?.adds.includes('better-picture') ? 'Sharper pictures that are in use stay.' : ''}</small></p>
          <button class="do" onclick={() => (sure = '')}>Keep</button><button class="do danger" disabled={busy} onclick={() => uninstall(p)}>Uninstall</button></div>{/if}
      {/if}
    </section>
  {/each}
  {#if all.some(p => p.asks?.adds.includes('portrait-clip'))}<p class="mock">Performers: {people.q ? `named like “${people.q}”, ` : ''}by {sortName(people.sort).toLowerCase()}. Change the list in <a href="#/performers">Performers</a>, then come back.</p>{/if}
  {#if others.length}
    <h3 class="phalf">More plugins</h3>
    {#each others as p (p.source + p.id)}
      <section class="sets offer1" id="s-{p.id}" data-offer={p.id}>
        {@render tile(p.name)}<div><h4>{p.name}<small>{p.version}</small></h4><p>{p.about || p.asks.adds.map(a => KINDS[a] ?? a).join('. ')}</p>
          <small>{p.from ? `From ${p.from}` : 'One of Alcova’s own'}{#if p.page}. <a href={p.page} target="_blank" rel="noreferrer">Read more</a>{/if}</small>
          {#if p.cant}<small class="cant1">{p.cant}</small>{:else}<details><summary>What it may do</summary><div class="may">{#each may(p.asks) as m (m)}<small>{m}</small>{/each}</div></details>{/if}</div>
        {#if !p.cant}<button class="do main" disabled={busy} aria-label="Install {p.name}" onclick={() => get(p)}>{getting === p.id ? 'Installing' : 'Install'}</button>{/if}
      </section>
    {/each}
  {/if}
  {#if from}
    <h3 class="phalf" id="s-sources">Where they come from</h3>
    <div class="sets">
      {#each from.sources as s (s.address)}<div class="set1"><div><h3>{s.name ?? (s.built_in ? 'Alcova’s own' : 'A source')}</h3>{#if s.built_in}<p>Comes with Alcova</p>{/if}<p class="path">{s.address}</p>{#if s.problem}<p class="new1">{s.problem}</p>{/if}</div><span class="many">{s.read_at ? `${num(s.plugins.length)} ${s.plugins.length === 1 ? 'plugin' : 'plugins'}` : ''}</span></div>{/each}
      {#if from.problem}<div class="set1 tall"><div><h3>The list of sources can’t be used</h3><p class="new1">{from.problem}</p></div></div>{/if}
      <div class="set1 tall"><div><h3>{from.sources.length ? 'Another source' : 'Name a source'}</h3><p>Write its address in <code>{from.file}</code> on the server:</p></div>
        <pre><code>sources = ["https://plugins.example.org/alcova.toml"]</code></pre>
        <p>Plugins are programs, and can do on this server what Alcova can. So sources are only named on the server itself, never from this page. Name those you trust.</p></div>
    </div>
  {/if}
{/if}
<style>
  .ptop { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin-bottom: 14px; }
  .ptop h2 { flex: 1; margin: 0; }
  .ptop span { color: var(--dim); font-size: 14px; }
  .ptile { flex: none; display: grid; place-items: center; width: 42px; height: 42px; border-radius: calc(12px * var(--rs)); background: color-mix(in srgb, var(--accent) 16%, var(--up)); color: var(--ink); font-size: 19px; font-style: normal; font-weight: 750; }
  .plugin1:not(.on) .ptile { background: var(--up); color: var(--dim); }
  .pnews { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 0 0 14px; padding: 12px 14px; border-radius: calc(12px * var(--rs)); background: var(--up); }
  .pnews p { flex: 1 1 240px; margin: 0; }
  .pnews small { display: block; color: var(--dim); font-size: 14px; }
  .pnews small.new1, .new1 { color: var(--accent); font-weight: 600; }
  .pnews .do:not(.main, .danger) { background: var(--bg2); }
  .pnews .do:not(.main, .danger):hover { background: var(--ink); }
  .phalf { margin: 30px 0 12px; font-size: 19px; font-weight: 720; }
  .offer1 { display: flex; align-items: flex-start; gap: 12px; margin: 0 0 10px; padding-block: 16px; }
  .offer1 + .offer1 { margin-top: 0; }
  .offer1 > div { flex: 1; min-width: 0; }
  .offer1 h4 { font-size: 17px; font-weight: 680; }
  .offer1 h4 small { margin-left: 8px; color: var(--dim); font-size: 13px; font-weight: 450; }
  .offer1 small, .offer1 summary { color: var(--dim); font-size: 14px; }
  .offer1 a { color: var(--accent); }
  .offer1 summary { min-height: 34px; padding-top: 7px; cursor: pointer; }
  .offer1 .cant1 { display: block; color: var(--ink); }
  .pmay { border-top: 1px solid var(--line); }
  .pmay summary { display: flex; align-items: center; min-height: 52px; font-weight: 600; cursor: pointer; list-style: none; }
  .pmay summary::-webkit-details-marker { display: none; }
  .pmay summary::after { content: ""; width: 7px; height: 7px; margin: 0 5px 4px auto; border: solid var(--dim); border-width: 0 2px 2px 0; rotate: 45deg; }
  .pmay[open] summary::after { rotate: 225deg; margin-bottom: -4px; }
  .many { color: var(--dim); font-size: 14px; white-space: nowrap; }
  .set1 p.new1 { color: var(--accent); }
  pre { margin: 0; padding: 10px 12px; border-radius: calc(10px * var(--rs)); background: var(--up); white-space: pre-wrap; }
  code { overflow-wrap: anywhere; font-size: 13px; }
  .plugin1 { display: flow-root; margin-bottom: 14px; padding-bottom: 0; }
  .plugin1.on { box-shadow: inset 3px 0 0 var(--accent), inset 0 0 0 1px var(--edge); }
  h3 { margin: 0; }
  .phead { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 68px; padding: 12px 0; text-align: left; }
  .phead span { flex: 1; min-width: 0; }
  .phead b { display: block; font-size: 17px; font-weight: 680; }
  .phead small { display: block; color: var(--dim); font-size: 14px; font-weight: 450; }
  .phead b small { display: inline; margin-left: 8px; font-size: 13px; }
  .phead::after { content: ""; flex: none; width: 8px; height: 8px; margin: 0 4px 4px; border: solid var(--dim); border-width: 0 2px 2px 0; rotate: 45deg; }
  .phead[aria-expanded=true]::after { rotate: 225deg; margin-bottom: -4px; }
  .plugin1:not(.on) .phead b { color: var(--dim); }
  .pstate { flex: none; padding: 3px 10px; border-radius: calc(8px * var(--rs)); box-shadow: inset 0 0 0 1.5px var(--line); color: var(--dim); font-size: 13px; font-style: normal; font-weight: 650; white-space: nowrap; }
  .pstate.on { background: var(--accent); box-shadow: none; color: var(--on); }
  .pstate.waiting, .pstate.bad { box-shadow: inset 0 0 0 1.5px var(--accent); color: var(--ink); }
  .plugin1 > :global(.lines) { padding: 8px 0; border-top: 1px solid var(--line); }
  .may { padding: 0 0 12px; }
  .may small { display: block; color: var(--dim); font-size: 14px; }
  .kept { margin: 0; padding: 0 0 12px; color: var(--dim); font-size: 14px; }
  .buttons { align-items: center; padding: 14px 0 16px; border-top: 1px solid var(--line); }
  .buttons span { flex: 1 1 200px; color: var(--dim); font-size: 14px; }
  @media (max-width: 760px) { .buttons span { flex-basis: 100%; } }
  .plugin1 + .plugin1 { margin-top: 0; }
  .pick1 { flex: none; position: relative; }
  .pick1::after { content: ""; position: absolute; right: 15px; top: 15px; width: 7px; height: 7px; border: solid var(--dim); border-width: 0 2px 2px 0; rotate: 45deg; pointer-events: none; }
  select { appearance: none; min-height: 42px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); padding: 0 36px 0 14px; color: var(--ink); font-size: 16px; }
</style>
