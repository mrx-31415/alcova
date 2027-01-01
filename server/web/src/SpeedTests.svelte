<script lang="ts">
  import { tick } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { everything, lay, short } from './lib/flame'
  import { ago, num } from './lib/format'
  import { before, says } from './lib/speed-tests'
  import Flame from './Flame.svelte'
  import SpeedHistory from './SpeedHistory.svelte'
  /** The same requests again and again, to tell whether something became faster or slower. `add` is one that was chosen from what was measured. */
  let { add = null, added }: { add?: Schemas['SpeedRequest'] | null; added?: () => void } = $props()
  type Row = { name: string; method: 'GET' | 'POST'; path: string; body: string; limit: string }
  let suites = $state.raw<Schemas['SpeedSuite'][]>([]), runs = $state.raw<Schemas['SpeedRunAbout'][]>([]), plans = $state.raw<Schemas['SpeedPlan'][]>([]), now = $state.raw<Schemas['SpeedNow'] | null>(null), all = $state(false), report = $state.raw<Schemas['SpeedRun'] | null>(null)
  let at = $state(0), times = $state(30), to = $state<number | null>(null), zoom = $state<string[]>([]), wrong = $state(''), editing = $state<{ id: number; name: string; rows: Row[] } | null>(null)
  const suite = $derived(suites.find(s => s.id === at)), plan = $derived(plans.find(p => p.suite === at)), listed = $derived(all ? runs : runs.slice(0, 20)), others = $derived(report ? runs.filter(r => r.id !== report!.id && r.suite === report!.suite && r.optimized === report!.optimized) : [])
  const flame = $derived(everything((report?.requests ?? []).flatMap(r => r.took ? [{ ...r.took, request: r.asked.name ?? '', at: r.asked.path }] : []))), blocks = $derived(lay(flame, zoom))
  const when = (s: number) => new Date(s * 1000).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
  async function attempt(f: () => Promise<unknown>) { wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } }
  async function read() { [suites, runs, plans, now] = await Promise.all([api.get<Schemas['SpeedSuite'][]>('/speed/suites'), api.get<Schemas['SpeedRunAbout'][]>('/speed/runs'), api.get<Schemas['SpeedPlan'][]>('/speed/plans'), api.get<Schemas['SpeedNow'] | null>('/speed/now')]) }
  $effect(() => { attempt(async () => { await read(); if (now) at = now.suite }) })
  // While one runs, until it is done; then its report opens.
  const running = $derived(now?.run)
  $effect(() => {
    if (running == null) return
    const id = running, t = setInterval(() => attempt(async () => {
      now = await api.get<Schemas['SpeedNow'] | null>('/speed/now')
      if (now) return
      await read()
      if (runs.some(r => r.id === id)) await show(id); else wrong = 'It ended before one round was done'
    }), 700)
    return () => clearInterval(t)
  })
  async function show(id: number, next?: number | null) {
    const about = runs.find(r => r.id === id), other = next === undefined ? about && before(about, runs)?.id : next
    report = await api.get<Schemas['SpeedRun']>(`/speed/runs/${id}${other == null ? '' : '?to=' + other}`); to = other ?? null; zoom = []
  }
  const start = () => attempt(async () => { report = null; now = await api.post<Schemas['SpeedNow']>(`/speed/suites/${at}/run`, { times }) })
  const byItself = (every: string) => attempt(async () => { try { await (every ? api.put(`/speed/plans/${at}`, { every, times }) : api.delete(`/speed/plans/${at}`)) } finally { plans = await api.get<Schemas['SpeedPlan'][]>('/speed/plans') } })
  const row = (r: Schemas['SpeedRequest']): Row => ({ name: r.name ?? '', method: r.method, path: r.path, body: r.body ? JSON.stringify(r.body) : '', limit: r.limit_ms == null ? '' : String(r.limit_ms) })
  /** A suite that comes with Alcova becomes a new one. */
  const edit = (s?: Schemas['SpeedSuite']) => (editing = { id: s?.id ?? 0, name: !s ? '' : s.id ? s.name : 'My own', rows: s ? s.requests.map(row) : [row({ name: '', method: 'GET', path: '' })] })
  $effect(() => { if (add && suites.length) { const own = suites.find(s => s.id === at && s.id) ?? suites.find(s => s.id); edit(own); if (!own) editing!.rows = []; editing!.rows.push(row(add)); added?.() } })
  const save = () => attempt(async () => {
    const e = editing!
    const requests = e.rows.filter(r => r.path.trim()).map(r => { let body: unknown; if (r.method === 'POST') try { body = JSON.parse(r.body || '{}') } catch { throw new Error(`What is sent to ${r.path} isn’t JSON`) } return { name: r.name, method: r.method, path: r.path, ...(body === undefined ? {} : { body }), ...(String(r.limit ?? '').trim() ? { limit_ms: Number(r.limit) } : {}) } })
    const b = { name: e.name, requests }, s = e.id ? await api.put<Schemas['SpeedSuite']>('/speed/suites/' + e.id, b) : await api.post<Schemas['SpeedSuite']>('/speed/suites', b)
    await read(); at = s.id; editing = null
  })
  const remove = () => attempt(async () => { await api.delete('/speed/suites/' + editing!.id); at = 0; await read(); editing = null })
  const forget = () => attempt(async () => { await api.delete('/speed/runs/' + report!.id); report = null; await read() })
</script>
<p class="hint2">Asks the same requests many times and keeps the times, so you can tell whether something became faster or slower. Work in the background waits meanwhile. Only requests that change nothing can be in a suite.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if editing}<form class="ed" aria-label="Suite" onsubmit={e => { e.preventDefault(); save() }}>
  <label>Name<input bind:value={editing.name} required maxlength="60" autocomplete="off" /></label>
  {#each editing.rows as r, i (r)}<fieldset><legend class="sr">Request {i + 1}</legend>
    <select aria-label="Method" bind:value={r.method}><option>GET</option><option>POST</option></select><input class="path" aria-label="Address" placeholder={'/scenes/{scene}'} bind:value={r.path} spellcheck="false" autocomplete="off" />
    {#if r.method === 'POST'}<input class="path full" aria-label="What is sent" placeholder={'{"limit": 40}'} bind:value={r.body} spellcheck="false" autocomplete="off" />{/if}
    <input class="called" aria-label="Called" placeholder="Called (optional)" bind:value={r.name} autocomplete="off" /><input class="limit" aria-label="Limit in milliseconds" placeholder="Limit, ms" inputmode="decimal" bind:value={r.limit} autocomplete="off" />
    <button type="button" class="do" aria-label="Remove request {i + 1}" onclick={() => editing!.rows.splice(i, 1)}>Remove</button></fieldset>{/each}
  <p class="hint2">{'{scene}'}, {'{performer}'}, {'{studio}'}, {'{tag}'}, {'{moment}'} and {'{picture}'} stand for the first one in your library. With a limit, a run fails when the typical time is longer.</p>
  <div class="logbar"><button type="button" class="do" onclick={() => editing!.rows.push(row({ name: '', method: 'GET', path: '' }))}>Add a request</button><button class="do main">Save</button><button type="button" class="do" onclick={() => (editing = null)}>Cancel</button>{#if editing.id}<button type="button" class="do danger" onclick={remove}>Remove the suite</button>{/if}</div>
</form>
{:else}
  <div class="logbar" role="group" aria-label="Run a suite">
    <label class="sel">Suite <select aria-label="Suite" bind:value={at} disabled={!!now}>{#each suites as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</select></label>
    <label class="sel">Times <select aria-label="Times" bind:value={times} disabled={!!now}>{#each [10, 30, 100] as n (n)}<option>{n}</option>{/each}</select></label>
    {#if now}<button class="do" onclick={() => attempt(() => api.delete('/speed/now'))}>Stop</button>{:else}<button class="do main" disabled={!suite} onclick={start}>Run</button><button class="do" disabled={!suite} onclick={() => edit(suite)}>{at ? 'Edit' : 'Copy and edit'}</button><button class="do" onclick={() => edit()}>New suite</button>{/if}
  </div>
  {#if suite}<div class="logbar own1"><label class="sel">Runs by itself <select aria-label="Runs by itself" value={plan?.every ?? ''} onchange={e => byItself(e.currentTarget.value)}><option value="">Never</option><option value="night">Every night</option><option value="week">Every week</option></select></label>
    {#if plan}<p class="hint2">Each {num(plan.times)} times, between 1 and 6 at night when nothing else goes on. {plan.missed_at ? `The computer was too busy ${ago(plan.missed_at)}.` : plan.last_at ? `It last did ${ago(plan.last_at)}.` : ''}</p>{/if}</div>{/if}
  {#if now}<div role="status"><p class="hint2">{now.settling ? 'Waits for work in the background to end…' : `Running ${now.name}: ${num(now.done)} of ${num(now.total)} requests`}</p><progress max={now.total} value={now.done} aria-label="How far it is"></progress></div>
  {:else if suite && !report}<details><summary>{suite.requests.length} {suite.requests.length === 1 ? 'request' : 'requests'} in {suite.name}</summary><ul class="asks">{#each suite.requests as r (r.name)}<li>{r.name}<small>{r.method} {r.path}{r.limit_ms == null ? '' : `, at most ${short(r.limit_ms)}`}</small></li>{/each}</ul></details>{/if}
  {#if report}{@const r = report}<section aria-label="Report">
    <h3>{r.name}, {when(r.at)}{#if r.passed != null}<span class={r.passed ? 'good' : 'bad'}>{r.passed ? 'Passed' : 'Failed'}</span>{/if}</h3>
    <p class="hint2">Each asked {num(r.times)} times by Alcova {r.version}{r.optimized ? '' : ', a development build, which is several times slower than a release'}. {num(r.scenes)} scenes.</p>
    {#if r.disturbed}<p class="wrong">Other work on this computer went on meanwhile, so these times can be far too long. Run it again when it is quiet.</p>{/if}
    <div class="logbar">{#if others.length}<label class="sel">Compared with <select aria-label="Compared with" value={to} onchange={e => { const v = e.currentTarget.value; attempt(() => show(r.id, v ? Number(v) : null)) }}><option value={null}>nothing</option>{#each others as o (o.id)}<option value={o.id}>{when(o.at)}, {o.version}</option>{/each}</select></label>{/if}<button class="do" onclick={() => (report = null)}>Close</button><button class="do" onclick={forget}>Forget this run</button></div>
    <div class="wide"><table><thead><tr><th scope="col">Request</th><th scope="col">Typical</th>{#if to != null}<th scope="col">Change</th>{/if}<th scope="col">Slowest 5%</th><th scope="col">Worst</th><th scope="col">Limit</th></tr></thead>
      <tbody>{#each r.requests as x (x.asked.name)}<tr><th scope="row">{x.asked.name}{#if x.error}<small class="bad">{x.error}</small>{/if}</th><td>{x.took ? short(x.took.median_ms) : ''}</td>{#if to != null}<td class={x.change?.verdict === 'faster' ? 'good' : x.change?.verdict === 'slower' ? 'bad' : ''} title={x.change ? 'It was ' + short(x.change.before_ms) : undefined}>{says(x.change)}</td>{/if}<td>{x.took ? short(x.took.p95_ms) : ''}</td><td>{x.took ? short(x.took.worst_ms) : ''}</td><td class={x.passed === false ? 'bad' : ''}>{x.asked.limit_ms == null ? '' : `${short(x.asked.limit_ms)}${x.passed ? ' ✓' : ' ✗'}`}</td></tr>{/each}</tbody></table></div>
    {#if to != null}<p class="hint2">{r.disturbed || runs.find(x => x.id === to)?.disturbed ? 'Nothing can be said when other work went on during one of the two runs.' : 'A change counts when it is 10% or more and larger than what the times differ by themselves. For small changes, ask 100 times.'}</p>{/if}
    <h3>Where the time went</h3><Flame {blocks} of={flame.ms} label="Where the time of this run went" press={b => (zoom = b.path)} />
  </section>{/if}
  {#if suites.length}<SpeedHistory suite={at} turn={runs} open={id => attempt(async () => { await show(id); await tick(); document.querySelector('section[aria-label=Report]')?.scrollIntoView({ block: 'start' }) })} />{/if}
  {#if runs.length}<h3>Runs</h3><div class="wide"><table aria-label="Runs"><thead><tr><th scope="col">When</th><th scope="col">Suite</th><th scope="col">Version</th><th scope="col">All together</th><th scope="col">Result</th></tr></thead>
    <tbody>{#each listed as x (x.id)}<tr class:open={report?.id === x.id}><th scope="row"><button title={ago(x.at)} onclick={() => attempt(() => show(x.id))}>{when(x.at)}</button></th><td>{x.name}{#if x.planned}<small>by itself</small>{/if}</td><td>{x.version}{x.optimized ? '' : ' dev'}</td><td>{short(x.typical_ms)}</td><td class={x.passed === false ? 'bad' : ''}>{x.disturbed ? 'Disturbed' : x.passed == null ? '' : x.passed ? 'Passed' : 'Failed'}</td></tr>{/each}</tbody></table></div>{#if runs.length > listed.length}<button class="do more1" onclick={() => (all = true)}>Show all {num(runs.length)}</button>{/if}{/if}
{/if}
<style>
  h3 { margin-top: 22px; } h3 span { margin-left: 10px; font-size: 14px; } .good { color: var(--good); } .bad { color: var(--bad); }
  .own1 { margin-top: 10px; } .own1 p { flex: 1 1 260px; margin: 0; }
  progress { width: 100%; height: 8px; accent-color: var(--accent); }
  .ed { display: grid; gap: 10px; margin-top: 14px; } .ed label { display: grid; gap: 4px; }
  .ed :is(input, select) { height: 42px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); }
  fieldset { display: flex; flex-wrap: wrap; gap: 8px; margin: 0; padding: 10px 0 0; border: 0; border-top: 1px solid var(--line); }
  .path { flex: 1 1 260px; font-family: ui-monospace, Menlo, Consolas, monospace; font-size: 13.5px; } .full { flex-basis: 100%; } .called { flex: 1 1 160px; } .limit { flex: 0 1 110px; }
  .asks { margin: 0; padding: 0; list-style: none; } .asks li { padding: 6px 0; border-bottom: 1px solid var(--line); } small { display: block; color: var(--dim); overflow-wrap: anywhere; } small.bad { color: var(--bad); }
  .wide { overflow-x: auto; margin-top: 8px; } table { width: 100%; border-collapse: collapse; font-size: 14px; font-variant-numeric: tabular-nums; }
  :is(th, td) { height: 40px; padding: 0 8px; border-bottom: 1px solid var(--line); text-align: right; font-weight: 500; white-space: nowrap; } thead th { color: var(--dim); font-weight: 600; }
  :is(th, td):first-child { padding-left: 0; text-align: left; } tbody th { min-width: 150px; white-space: normal; overflow-wrap: anywhere; } tbody th button { min-height: 40px; text-align: left; } tbody th button:hover, .open th { color: var(--accent); }
</style>
