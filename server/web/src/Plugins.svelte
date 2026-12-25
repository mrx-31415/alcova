<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, num } from './lib/format'
  import { body, people, SORTS } from './lib/people.svelte'
  import { app } from './lib/state.svelte'
  import PluginLabels from './PluginLabels.svelte'
  /** Plugins the administrator put in the server's plugins folder: what each may do, what it made, and which performers it makes it for. */
  type Plugin = Schemas['Plugin']
  let all = $state<Plugin[] | null>(null), wrong = $state(''), note = $state(''), busy = $state(false), sure = $state('')
  const read = async () => { [all, machines] = await Promise.all([api.get<Plugin[]>('/plugins'), api.get<Schemas['Worker'][]>('/workers')]) }
  async function save(f: () => Promise<unknown>, done = '') { wrong = note = ''; busy = true; try { await f(); note = done } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  read().catch(e => (wrong = (e as Error).message))
  const put = (id: string, change: Schemas['Change'], done = '') => save(async () => { const p = await api.put<Plugin>('/plugins/' + id, change); open[id] = true; all = all!.map(x => (x.id === id ? p : x))
    // Settings that need a plugin show or hide with it.
    if (change.on != null && app.me) app.me.made_by = (await api.get<Schemas['Me']>('/me')).made_by }, done)
  const KINDS: Record<string, string> = { 'portrait-clip': 'Moving portraits of performers', moments: 'Moments it finds, once you agree to each', recommendations: 'Lists of scenes, for each person who asks for them', pages: 'Pages of its own, for each person who asks for its lists' }
  const READS: Record<string, string> = { 'performer.photo': "Performers' photos", 'scene.video': 'The video of a scene it is asked to look at', 'person.library': 'What a person watched, rated and can see, once that person asks for lists' }
  function may(p: Schemas['Permissions']) {
    return [...p.adds.map(a => `Adds ${(KINDS[a] ?? a).toLowerCase()}`), ...p.reads.map(r => `Reads ${(READS[r] ?? r).toLowerCase()}`), ...(p.store ? [`Keeps up to ${bytes(p.store)} of its own`] : []),
      ...(p.sites.length ? [`Reaches ${p.sites.join(', ')}`] : ['Reaches no other sites']), ...(p.gpu ? ['Uses the graphics card'] : [])]
  }
  const more = (p: Plugin) => p.asks && p.granted ? may(p.asks).filter(x => !may(p.granted!).includes(x)) : []
  const sortName = (s?: string | null) => SORTS.find(([k]) => k === s)?.[1] ?? 'Scenes'
  function chosen(p: Plugin) {
    const q = p.selection.query as Record<string, unknown>, set = Object.entries(q).filter(([k, v]) => !['sort', 'desc', 'q'].includes(k) && v != null && v !== false && !(Array.isArray(v) && !v.length))
    return `${q.q ? `Named like “${q.q}”, ` : ''}${set.length ? `${set.length} ${set.length === 1 ? 'filter' : 'filters'}, ` : 'Everyone with a photo, '}by ${sortName(q.sort as string).toLowerCase()}${q.desc ? ', reversed' : ''}`
  }
  const PLACES: Record<Schemas['Place'], [string, string]> = { here: ['Here', 'On this server'], away: ['Elsewhere', 'Only on the worker machines picked below. Jobs wait while none is on'], either: ['Either', 'On the worker machines picked below while one is on, here otherwise'] }
  let machines = $state<Schemas['Worker'][]>([])
  const pick = (p: Plugin, id: number, on: boolean) => put(p.id, { workers: on ? [...p.workers, id] : p.workers.filter(w => w !== id) })
  /** Which are open, once someone said. Until then those that need something, the one in the address, or the only one. */
  const open = $state<Record<string, boolean>>({})
  const shows = (p: Plugin) => open[p.id] ?? (!!p.problem || p.state === 'waiting' || all?.length === 1)
  $effect(() => { if (app.path[1] === 'plugins' && app.path[2]) open[app.path[2]] = true })
  const called = (k: string) => k[0].toUpperCase() + k.slice(1).replaceAll('_', ' ')
  const settings = (p: Plugin) => Object.entries(p.settings as Record<string, unknown>)
</script>
{#snippet allows(p: Plugin)}{#each may(p.asks!) as m (m)}<small class:new1={more(p).includes(m)}>{m}</small>{/each}{/snippet}
<h2>Plugins</h2>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if all}
  {#if !all.length}<div class="sets"><div class="set1 tall"><div><h3>No plugins yet</h3><p>Put a plugin's folder in the plugins folder of the server's data. It shows here, off until you turn it on.</p></div></div></div>{/if}
  {#each all as p (p.id)}
    <section class="sets plugin1" class:on={p.state === 'on'} id="s-{p.id}" data-plugin={p.id}>
      <h3><button class="phead" aria-expanded={shows(p)} data-main={p.state === 'on' || p.problem ? '' : undefined} onclick={() => (open[p.id] = !shows(p))}>
        <span><b>{p.name ?? p.id}{#if p.version}<small>{p.version}</small>{/if}</b><small>{p.problem ? 'It can’t be used as it is' : p.state === 'waiting' ? 'This version asks for more than you allowed' : p.asks!.adds.map(a => KINDS[a] ?? a).join('. ')}</small></span>
        <i class="pstate {p.problem ? 'bad' : p.state}">{p.problem ? 'Problem' : p.state === 'on' ? 'On' : p.state === 'waiting' ? 'Needs your OK' : 'Off'}</i></button></h3>
      {#if shows(p)}
        {#if p.problem}<p class="wrong">{p.problem}</p>{/if}
        {#if p.asks}
          {#if p.state !== 'on'}<div class="lines"><div class="wrap1"><span><b>Turning it on allows it to</b>{@render allows(p)}</span>
            <button class="do main" data-main disabled={busy} onclick={() => put(p.id, { on: true }, p.asks!.adds.includes('portrait-clip') ? 'On. It starts with the first performers by itself.' : p.asks!.adds.includes('recommendations') ? 'On. Each person can ask for lists on its page in the menu.' : 'On. Ask it to look on the page of a scene.')}>{p.state === 'waiting' ? 'Allow the new version' : 'Allow and turn on'}</button></div></div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('moments')}<p class="kept">To use it, open a scene and press Find moments below the player.</p>{/if}
          {#if settings(p).length}<div class="lines">{#each settings(p) as [k, v] (k)}<div><span><b>{called(k)}</b>{#if p.help[k]}<small>{p.help[k]}</small>{/if}</span>
            {#if typeof v === 'boolean'}<button class="flip" role="switch" aria-checked={v} aria-label={called(k)} onclick={() => put(p.id, { settings: { [k]: !v } as never })}><i></i></button>
            {:else if p.choices?.[k]}<label class="fld pick1"><select aria-label={called(k)} value={v as string} onchange={e => put(p.id, { settings: { [k]: e.currentTarget.value } as never })}>{#each p.choices[k] as c (c)}<option>{c}</option>{/each}</select></label>
            {:else}<label class="fld"><input type={typeof v === 'number' ? 'number' : 'text'} aria-label={called(k)} value={v as string} onchange={e => put(p.id, { settings: { [k]: typeof v === 'number' ? +e.currentTarget.value : e.currentTarget.value } as never })} /></label>{/if}</div>{/each}</div>{/if}
          {#if p.asks.adds.includes('portrait-clip')}<div class="lines"><div class="wrap1"><span><b>For which performers</b><small>{chosen(p)}{p.selection.limit ? `, at most ${num(p.selection.limit)}` : ''}</small></span>
            <button class="do" disabled={busy} title="Filter and sort the performers list first" onclick={() => put(p.id, { selection: { query: { ...body(), photo: true }, limit: p.selection.limit } }, 'It uses the performers list as it is now')}>Use the list as it is now</button></div>
            <div><span><b>At most</b><small>None is all of them</small></span><label class="fld"><input type="number" min="1" aria-label="At most this many performers" value={p.selection.limit ?? ''} onchange={e => put(p.id, { selection: { query: p.selection.query, limit: e.currentTarget.value ? +e.currentTarget.value : null } })} /></label></div></div>{/if}
          {#if !p.asks.adds.includes('recommendations')}<div class="lines"><div class="wrap1"><span><b>Where it runs</b><small>{PLACES[p.place][1]}</small></span>
            <div class="seg" role="group" aria-label="Where it runs">{#each Object.entries(PLACES) as [k, [label]] (k)}<button aria-pressed={p.place === k} disabled={busy} onclick={() => put(p.id, { place: k as Schemas['Place'] })}>{label}</button>{/each}</div></div>
            {#if p.place !== 'here'}
              {#each machines as w (w.id)}<div><span><b>{w.name}</b><small>{w.asleep ? `${w.waking ?? 'Asleep or off'}, seen ${ago(w.seen_at!)}` : w.job ? 'Working on a job' : w.seen_at ? `Asked for work ${ago(w.seen_at)}` : 'Not seen yet'}</small></span><button class="flip" role="switch" aria-checked={p.workers.includes(w.id)} aria-label={`Use ${w.name}`} disabled={busy} onclick={() => pick(p, w.id, !p.workers.includes(w.id))}><i></i></button></div>
              {:else}<div><span><b>No worker machines yet</b><small><a href="#/settings/work">Add one under Background work</a></small></span></div>{/each}
            {/if}
          </div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('moments')}<PluginLabels id={p.id} />{/if}
          {#if p.state === 'on'}<details class="whobox"><summary>What it may do</summary><div class="may">{@render allows(p)}</div></details>{/if}
        {/if}
        {#if p.media || p.store_bytes}<p class="kept">{[p.media ? `Made ${num(p.media)}, ${bytes(p.media_bytes)}` : '', p.store_bytes ? `Keeps ${bytes(p.store_bytes)} of its own` : ''].filter(Boolean).join('. ')}</p>{/if}
        <div class="buttons">
          {#if p.state === 'on'}<button class="do" disabled={busy} onclick={() => put(p.id, { on: false })}>Turn off</button>{/if}
          {#if p.media}<button class="do" disabled={busy} onclick={() => save(async () => { await api.delete(`/plugins/${p.id}/media`); await read() }, 'Deleted. It makes them again while it is on.')}>Free {bytes(p.media_bytes)}</button>{/if}
          {#if p.state !== 'on'}{#if sure === p.id}<button class="do" onclick={() => (sure = '')}>Keep</button><button class="do danger" onclick={() => save(async () => { await api.delete('/plugins/' + p.id); sure = ''; await read() }, 'Removed, with its folder')}>Remove its folder</button>{:else}<button class="do" onclick={() => (sure = p.id)}>Remove</button>{/if}{/if}
        </div>
      {/if}
    </section>
  {/each}
  <p class="mock">Performers: {people.q ? `named like “${people.q}”, ` : ''}by {sortName(people.sort).toLowerCase()}. Change the list in <a href="#/performers">Performers</a>, then come back.</p>
{/if}
<style>
  .plugin1 { margin-bottom: 14px; padding-bottom: 0; }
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
  .buttons { padding: 14px 0 16px; }
  .plugin1 + .plugin1 { margin-top: 0; }
  .pick1 { flex: none; position: relative; }
  .pick1::after { content: ""; position: absolute; right: 15px; top: 15px; width: 7px; height: 7px; border: solid var(--dim); border-width: 0 2px 2px 0; rotate: 45deg; pointer-events: none; }
  select { appearance: none; min-height: 42px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); padding: 0 36px 0 14px; color: var(--ink); font-size: 16px; }
</style>
