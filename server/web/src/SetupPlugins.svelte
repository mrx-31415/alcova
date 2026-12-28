<script lang="ts">
  import type { Snippet } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { SYSTEMS, line, local, system, type System } from './lib/machines'
  import { may } from './lib/plugins'
  import Icon from './Icon.svelte'
  import PluginTrial from './PluginTrial.svelte'
  /** The plugin that finds moments: whether one wants it, where it runs, and which choices suit that computer. */
  type Plugin = Schemas['Plugin']
  let { page, videos, plugin = $bindable(), trial = $bindable(), wanted = $bindable(), machine = $bindable(), nav, to, on }: {
    page: string; videos: number; plugin: Plugin | null; trial: Schemas['Trial'] | null; /** The switch, before anything is installed */ wanted: boolean; /** The other computer it runs on */ machine: Schemas['Worker'] | null
    nav: Snippet<[string, () => unknown, [string, () => unknown]?, boolean?]>; to: (page: string) => unknown; on: () => unknown } = $props()
  let from = $state.raw<Schemas['PluginSources'] | null>(null), looked = $state(false), busy = $state(false), wrong = $state('')
  const offer = $derived(from?.sources.filter(s => s.built_in).flatMap(s => s.plugins.map(p => ({ ...p, source: s.address }))).find(p => p.asks.adds.includes('moments')))
  const name = $derived(plugin?.name ?? offer?.name ?? ''), cant = $derived(plugin ? plugin.problem : offer?.cant)
  async function doing(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } busy = false }
  const change = (c: Schemas['Change']) => doing(async () => { plugin = await api.put<Plugin>('/plugins/' + plugin!.id, c) })
  /** What there is, from the list of Alcova's own plugins. It is asked for again if it was never read. */
  async function look() {
    looked = false
    await doing(async () => { from = await api.get<Schemas['PluginSources']>('/plugin-sources'); if (!offer && !plugin) from = await api.post<Schemas['PluginSources']>('/plugin-sources/look', {}) })
    looked = true
  }
  look()
  const flip = () => { wanted = !wanted; if (!wanted && plugin?.state === 'on') change({ on: false }) }
  const get = () => doing(async () => {
    if (!plugin) plugin = await api.post<Plugin>(`/plugins/${offer!.id}/install`, { source: offer!.source, version: offer!.version, allow: false })
    if (plugin.state !== 'on') plugin = await api.put<Plugin>('/plugins/' + plugin.id, { on: true })
    await to('where')
  })

  // Where it runs
  let away = $state(plugin?.place === 'away'), workers = $state.raw<Schemas['Worker'][]>([]), gpu = $state<boolean | null>(null), called = $state('Other computer'), made = $state.raw<Schemas['Joining'] | null>(null), sys = $state<System>('linux'), copied = $state(false)
  const picked = $derived(workers.find(w => plugin?.workers.includes(w.id)) ?? null)
  $effect(() => { if (!away) machine = null; else if (picked) machine = picked })
  async function readWorkers() { try { const [w, l] = await Promise.all([api.get<Schemas['Worker'][]>('/workers'), api.get<Schemas['ServerLoad']>('/server/load')]); workers = w; if (l.load) gpu = !!l.load.gpu } catch { /* the next look asks again */ } }
  $effect(() => { if (page !== 'where') return; readWorkers(); const t = setInterval(() => { if (!document.hidden) readWorkers() }, 2000); return () => clearInterval(t) })
  const here = () => { away = false; if (plugin?.place !== 'here') change({ place: 'here' }) }
  const take = (id: number) => change({ place: 'away', workers: [id] })
  const there = () => { away = true; if (picked) take(picked.id); else { const w = workers.find(w => w.joined); if (w) take(w.id) } }
  const add = (e: Event) => { e.preventDefault(); doing(async () => { made = await api.post<Schemas['Joining']>('/workers', { name: called }); plugin = await api.put<Plugin>('/plugins/' + plugin!.id, { place: 'away', workers: [made.id] }); await readWorkers() }) }
  const again = () => doing(async () => { made = await api.post<Schemas['Joining']>(`/workers/${picked!.id}/join`, {}) })
  const copy = async () => { try { await navigator.clipboard.writeText(line(made!, sys)); copied = true; setTimeout(() => (copied = false), 2000) } catch { getSelection()?.selectAllChildren(document.getElementById('setup-line')!) } }
</script>
{#if page === ''}
  <h1 tabindex="-1">Want a hand with moments?</h1><p class="lead">Plugins add to Alcova, and all of them are optional. This one is made by the same people.</p>
  <div class="body">
    {#if name}
      <div class="sets" class:lit={wanted}><div class="set1"><div><h3>{name}</h3><p>Watches your videos and shows what happens when: a timeline in colour, moments and tags to add, and where the intro ends.</p></div>{#if !cant}<button class="flip" role="switch" aria-checked={wanted} aria-label={name} disabled={busy} onclick={flip}><i></i></button>{/if}</div>
        {#if cant}<p class="set1">{cant}</p>{:else if wanted && (plugin?.asks ?? offer?.asks)}<div class="set1 tall"><div><h3>What it may do</h3><ul class="may1">{#each may((plugin?.asks ?? offer!.asks)) as m (m)}<li>{m}</li>{/each}</ul></div></div>{/if}</div>
      <p class="note">What it finds waits for your OK. It is heavy work, so the next page asks where it runs. More plugins are in Settings, under Plugins.</p>
    {:else if !looked}<p class="trying" role="status"><i></i>Looking at what there is</p>
    {:else}<div class="sets"><div class="set1 tall"><div><h3>Alcova's plugins can't be shown now</h3><p>The server didn't get the list from the internet. You can add plugins at any time in Settings, under Plugins.</p></div><button class="do" disabled={busy} onclick={look}>Look again</button></div></div>{/if}
    {@render problem()}
  </div>
  {#if wanted && !cant}{#if plugin?.state === 'on'}{@render nav('Continue', () => to('where'))}{:else}{@render nav(busy ? 'Installing' : 'Allow and install', get, undefined, busy)}{/if}{:else}{@render nav(name ? 'Continue without' : 'Continue', on)}{/if}
{:else if page === 'where'}
  <h1 tabindex="-1">Where should {name} run?</h1><p class="lead">Looking at video is heavy work. A graphics card from NVIDIA makes it many times faster.</p>
  <div class="body">
    <div class="fills" role="radiogroup" aria-label="Where should {name} run?">
      <button class="opt pick2" role="radio" aria-checked={!away} disabled={busy} onclick={here}><Icon name="work" /><span><b>On this server</b><span>{gpu ? 'It has an NVIDIA graphics card, so this is the easiest.' : gpu === false ? 'No graphics card found here. It works on the processor, when nothing else needs it.' : 'It works when nothing else needs the server.'}{plugin?.runtime ? ` It needs ${plugin.runtime.replace('python-', 'Python ')} here.` : ''}</span></span></button>
      <button class="opt pick2" role="radio" aria-checked={away} disabled={busy} onclick={there}><Icon name="computer" /><span><b>On another computer</b><span>Such as a gaming PC. It works while that computer is on, and waits while it isn't.</span></span></button></div>
    {#if away}<div class="sets">
      {#each workers.filter(w => w.joined) as w (w.id)}<div class="set1"><div><h3>{w.name}</h3><p>{system(w)}</p></div>{#if plugin?.workers.includes(w.id)}<span class="ok" role="status"><Icon name="check" />{w.asleep ? 'Asleep or off' : 'Connected'}</span>{:else}<button class="do" disabled={busy} onclick={() => take(w.id)}>Use this one</button>{/if}</div>{/each}
      {#if made && picked && picked.id === made.id && !picked.joined}<div class="set1 tall"><div><h3>Run this on that computer</h3><p>In {sys === 'windows' ? 'PowerShell' : 'a terminal'}, within 10 minutes. It connects by itself, and starts again with the computer.</p></div>
        <div class="seg" role="group" aria-label="Its system">{#each SYSTEMS as [v, t] (v)}<button aria-pressed={sys === v} onclick={() => (sys = v)}>{t}</button>{/each}</div>
        <div class="cmd"><code id="setup-line">{line(made, sys)}</code><button class="do" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button></div>
        {#if local}<p class="warn">This page was opened as {location.hostname}, which only works on this computer. Open Alcova by its address on the network to get a line for another one.</p>{/if}
        <p class="trying" role="status"><i></i>Waiting for it to connect. You can also go on, and it joins later.</p></div>
      {:else if picked && !picked.joined}<div class="set1"><div><h3>{picked.name}</h3><p>It hasn't connected yet</p></div><button class="do" disabled={busy} onclick={again}>Show a new line</button></div>
      {:else if !workers.some(w => w.joined)}<form class="set1 tall" onsubmit={add}><label>What do you call that computer?<input bind:value={called} required maxlength="60" autocomplete="off" /></label><button class="do main" disabled={busy}>Connect it</button></form>{/if}
    </div>{/if}
    {@render problem()}
  </div>
  {@render nav('Continue', () => plugin?.trial ? to('test') : on(), undefined, away && !picked)}
{:else}
  <h1 tabindex="-1">Find what suits your hardware</h1><p class="lead">{name} can try its choices for a few seconds each with one of your videos, and take the best one. You can go on meanwhile.</p>
  <div class="body">
    {#if plugin && videos}<div class="sets">{#key plugin.id}<PluginTrial {plugin} {busy} bind:trial use={async s => { await change({ settings: s as never }); const bad = wrong; wrong = ''; return bad }} />{/key}</div>
    {:else}<p class="note">There is no video to try it with yet. You can do this later in Settings, under Plugins.</p>{/if}
    {#if plugin}<div class="sets"><div class="set1"><div><h3>Run on new scenes by itself</h3><p>Those found from now on, after everything else there is to do. Off, you start it on the scenes you pick.</p></div><button class="flip" role="switch" aria-checked={plugin.scans.new_scenes} aria-label="Run on new scenes by itself" disabled={busy} onclick={() => change({ scans: { ...plugin!.scans, new_scenes: !plugin!.scans.new_scenes } })}><i></i></button></div></div>{/if}
    {@render problem()}
  </div>
  {@render nav(!videos || trial?.tried.length || trial && trial.state !== 'no' ? 'Continue' : 'Skip the test', on)}
{/if}
{#snippet problem()}{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{/snippet}
<style>
  .sets { box-shadow: inset 0 0 0 1px var(--line); } .sets.lit { box-shadow: inset 0 0 0 2px var(--accent); } p.set1 { color: var(--warn); }
  .fills { display: grid; gap: 10px; } .opt { display: flex; gap: 15px; align-items: flex-start; width: 100%; padding: 17px 18px; border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); text-align: left; } .opt:hover { background: var(--up); }
  .opt :global(svg) { flex: none; margin-top: 1px; color: var(--accent); } .opt b { display: block; font-weight: 680; font-size: 17px; line-height: 1.3; } .opt span span { display: block; margin-top: 2px; color: var(--dim); font-size: 15px; }
  .note { color: var(--dim); font-size: 14.5px; } .warn { color: var(--warn); } label { display: grid; gap: 6px; font-weight: 600; } input { width: 100%; height: 50px; padding: 0 15px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--bg); box-shadow: inset 0 0 0 1px var(--line); font-size: 16px; }
  .trying { display: flex; align-items: center; gap: 10px; color: var(--dim); } .trying i { flex: none; width: 9px; height: 9px; border-radius: 50%; background: var(--accent); animation: pulse 1.4s infinite alternate; } @keyframes pulse { to { opacity: .2; } }
  .sets :global(.lines) { padding: 6px 0; }
  .may1 { margin: 6px 0 0; padding-left: 18px; color: var(--dim); font-size: 15px; } .may1 li + li { margin-top: 3px; }
  .cmd { display: flex; align-items: center; gap: 12px; padding: 10px 10px 10px 14px; border-radius: calc(12px * var(--rs)); background: var(--bg); } .cmd code { flex: 1; min-width: 0; font: 14px/1.5 ui-monospace, monospace; overflow-wrap: anywhere; user-select: all; }
  .ok { flex: none; color: var(--good); display: flex; align-items: center; gap: 6px; font-weight: 600; } .pick2[aria-checked='true'] { box-shadow: inset 0 0 0 2px var(--accent); }
  form label { width: 100%; }
  @media (prefers-reduced-motion: reduce) { .trying i { animation: none; } }
  @media (max-width: 520px) { .cmd { display: grid; } }
</style>
