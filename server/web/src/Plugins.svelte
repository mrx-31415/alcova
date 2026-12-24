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
  const put = (id: string, change: Schemas['Change'], done = '') => save(async () => { const p = await api.put<Plugin>('/plugins/' + id, change); all = all!.map(x => (x.id === id ? p : x))
    // Settings that need a plugin show or hide with it.
    if (change.on != null && app.me) app.me.made_by = (await api.get<Schemas['Me']>('/me')).made_by }, done)
  const KINDS: Record<string, string> = { 'portrait-clip': 'Moving portraits of performers', moments: 'Moments it finds, once you agree to each', recommendations: 'Lists of scenes, for each person who asks for them' }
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
  const settings = (p: Plugin) => Object.entries(p.settings as Record<string, unknown>)
</script>
<h2>Plugins</h2>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if all}
  <div class="sets">
    {#if !all.length}<div class="set1 tall"><div><h3>No plugins yet</h3><p>Put a plugin's folder in the plugins folder of the server's data. It shows here, off until you turn it on.</p></div></div>{/if}
    {#each all as p (p.id)}
      <div class="set1 tall plugin1" id="s-{p.id}" data-plugin={p.id}>
        <div><h3>{p.name ?? p.id}{#if p.version} <small>{p.version}</small>{/if}</h3>
          {#if p.problem}<p class="wrong">{p.problem}</p>{:else if p.state === 'waiting'}<p>This version asks for more than you allowed. It is off until you agree.</p>{:else}<p>{p.state === 'on' ? 'On' : 'Off'}{p.media ? `. Made ${num(p.media)}, ${bytes(p.media_bytes)}` : ''}{p.store_bytes ? `. Keeps ${bytes(p.store_bytes)} of its own` : ''}</p>{/if}</div>
        {#if p.asks}<div class="lines"><div><span><b>{p.state === 'on' ? 'May' : 'Turning it on allows it to'}</b>{#each may(p.asks) as m (m)}<small class:new1={more(p).includes(m)}>{m}</small>{/each}</span>
          {#if p.state === 'on'}<button class="do" data-main disabled={busy} onclick={() => put(p.id, { on: false })}>Turn off</button>{:else}<button class="do main" data-main disabled={busy} onclick={() => put(p.id, { on: true }, p.asks!.adds.includes('portrait-clip') ? 'On. It starts with the first performers by itself.' : p.asks!.adds.includes('recommendations') ? 'On. Each person can ask for lists on the page For you.' : 'On. Ask it to look on the page of a scene.')}>{p.state === 'waiting' ? 'Allow the new version' : 'Allow and turn on'}</button>{/if}</div></div>
          {#if p.asks.adds.includes('portrait-clip')}<div class="lines"><div class="wrap1"><span><b>For which performers</b><small>{chosen(p)}{p.selection.limit ? `, at most ${num(p.selection.limit)}` : ''}</small></span>
            <button class="do" disabled={busy} title="Filter and sort the performers list first" onclick={() => put(p.id, { selection: { query: { ...body(), photo: true }, limit: p.selection.limit } }, 'It uses the performers list as it is now')}>Use the list as it is now</button></div>
            <div><span><b>At most</b><small>None is all of them</small></span><label class="fld"><input type="number" min="1" aria-label="At most this many performers" value={p.selection.limit ?? ''} onchange={e => put(p.id, { selection: { query: p.selection.query, limit: e.currentTarget.value ? +e.currentTarget.value : null } })} /></label></div></div>{/if}
          {#if p.state === 'on' && p.asks.adds.includes('moments')}<PluginLabels id={p.id} />{/if}
          {#if settings(p).length}<div class="lines">{#each settings(p) as [k, v] (k)}<div><span><b>{k.replaceAll('_', ' ')}</b>{#if p.help[k]}<small>{p.help[k]}</small>{/if}</span>
            {#if typeof v === 'boolean'}<button class="flip" role="switch" aria-checked={v} aria-label={k} onclick={() => put(p.id, { settings: { [k]: !v } as never })}><i></i></button>
            {:else}<label class="fld"><input type={typeof v === 'number' ? 'number' : 'text'} aria-label={k} value={v as string} onchange={e => put(p.id, { settings: { [k]: typeof v === 'number' ? +e.currentTarget.value : e.currentTarget.value } as never })} /></label>{/if}</div>{/each}</div>{/if}
          {#if !p.asks.adds.includes('recommendations')}<div class="lines"><div class="wrap1"><span><b>Where it runs</b><small>{PLACES[p.place][1]}</small></span>
            <div class="seg" role="group" aria-label="Where it runs">{#each Object.entries(PLACES) as [k, [label]] (k)}<button aria-pressed={p.place === k} disabled={busy} onclick={() => put(p.id, { place: k as Schemas['Place'] })}>{label}</button>{/each}</div></div>
            {#if p.place !== 'here'}
              {#each machines as w (w.id)}<div><span><b>{w.name}</b><small>{w.asleep ? `${w.waking ?? 'Asleep or off'}, seen ${ago(w.seen_at!)}` : w.job ? 'Working on a job' : w.seen_at ? `Asked for work ${ago(w.seen_at)}` : 'Not seen yet'}</small></span><button class="flip" role="switch" aria-checked={p.workers.includes(w.id)} aria-label={`Use ${w.name}`} disabled={busy} onclick={() => pick(p, w.id, !p.workers.includes(w.id))}><i></i></button></div>
              {:else}<div><span><b>No worker machines yet</b><small><a href="#/settings/work">Add one under Background work</a></small></span></div>{/each}
            {/if}
          </div>{/if}
        {/if}
        <div class="buttons">
          {#if p.media}<button class="do" disabled={busy} onclick={() => save(async () => { await api.delete(`/plugins/${p.id}/media`); await read() }, 'Deleted. It makes them again while it is on.')}>Free {bytes(p.media_bytes)}</button>{/if}
          {#if p.state !== 'on'}{#if sure === p.id}<button class="do" onclick={() => (sure = '')}>Keep</button><button class="do danger" onclick={() => save(async () => { await api.delete('/plugins/' + p.id); sure = ''; await read() }, 'Removed, with its folder')}>Remove its folder</button>{:else}<button class="do" onclick={() => (sure = p.id)}>Remove</button>{/if}{/if}
        </div>
      </div>
    {/each}
  </div>
  <p class="mock">Performers: {people.q ? `named like “${people.q}”, ` : ''}by {sortName(people.sort).toLowerCase()}. Change the list in <a href="#/performers">Performers</a>, then come back.</p>
{/if}
