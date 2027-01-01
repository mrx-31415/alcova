<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { everything, lay, short, sorted, timeline } from './lib/flame'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { fitting } from './lib/speed-tests'
  import Flame from './Flame.svelte'
  import SpeedTests from './SpeedTests.svelte'
  import Icon from './Icon.svelte'
  /** Where the time goes: measured while this is on, by kind of request, one by one, and by page. */
  type Column<T> = { key: string; name: string; of: (row: T) => string | number; show?: (row: T) => string }
  type Kind = Schemas['RequestTook']; type One = Schemas['Slow']; type Page = Schemas['PageTook']
  const ms = <T,>(key: string, name: string, of: (row: T) => number): Column<T> => ({ key, name, of, show: r => short(of(r)) })
  const clock = (at: number) => new Date(at * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  const KINDS: Column<Kind>[] = [{ key: 'name', name: 'Request', of: r => r.request }, { key: 'count', name: 'Times', of: r => r.count, show: r => num(r.count) }, ms('median', 'Typical', r => r.median_ms), ms('p95', 'Slowest 5%', r => r.p95_ms), ms('worst', 'Worst', r => r.worst_ms), ms('total', 'Together', r => r.total_ms), { key: 'up', name: 'Given up', of: r => r.given_up, show: r => num(r.given_up) }]
  const ONES: Column<One>[] = [{ key: 'name', name: 'Request', of: r => r.request }, { key: 'at', name: 'When', of: r => r.n, show: r => clock(r.at) }, { key: 'ms', name: 'Took', of: r => r.ms, show: r => (r.status == null ? 'over ' : '') + short(r.ms) }, ms('waited', 'Waiting', r => r.waited_ms), ms('database', 'Database', r => r.database_ms), ms('outside', 'Plugin or frames', r => r.outside_ms), ms('own', 'Alcova', r => r.own_ms)]
  const PAGES: Column<Page>[] = [{ key: 'name', name: 'Page', of: r => r.page }, { key: 'count', name: 'Times', of: r => r.done.count, show: r => num(r.done.count) }, ms('first', 'Something shows', r => r.first.median_ms), ms('done', 'Complete', r => r.done.median_ms), ms('p95', 'Slowest 5%', r => r.done.p95_ms), ms('worst', 'Worst', r => r.done.worst_ms)]
  let report = $state.raw<Schemas['TimingReport'] | null>(null), ones = $state.raw<One[]>([]), wrong = $state(''), busy = $state(false)
  let list = $state<'kinds' | 'ones' | 'pages'>('kinds'), q = $state(''), zoom = $state<string[]>([])
  let by = $state({ kinds: { key: 'total', down: true }, ones: { key: 'at', down: true }, pages: { key: 'done', down: true } })
  let tests = $state(false), chosen = $state.raw<Schemas['SpeedRequest'] | null>(null)
  let open = $state.raw<Schemas['Recording'] | null>(null)
  const on = $derived(!!app.me?.timings)
  $effect(() => { if (on) read() })
  async function read() {
    busy = true
    try { [report, ones] = await Promise.all([api.get<Schemas['TimingReport']>('/server/timings'), api.get<One[]>('/server/timings/recordings')]); wrong = '' } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function change(f: () => Promise<unknown>) { wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } }
  const flip = () => change(async () => { const to = !on; await api.patch('/settings', { timings: to }); report = null; ones = []; open = null; zoom = []; if (app.me) app.me.timings = to })
  const startOver = () => change(async () => { await api.delete('/server/timings'); open = null; zoom = []; await read() })
  const show = (r: One) => change(async () => { open = open?.n === r.n ? null : await api.get<Schemas['Recording']>('/server/timings/recordings/' + r.n) })
  const flame = $derived(everything(report?.requests ?? [])), blocks = $derived(lay(flame, zoom))
  function sort(key: string) { const now = by[list]; by[list] = now.key === key ? { key, down: !now.down } : { key, down: key !== 'name' } }
  const order = <T,>(rows: readonly T[], columns: Column<T>[]) => { const now = by[list]; return sorted(rows.filter(r => String(columns[0].of(r)).toLowerCase().includes(q.trim().toLowerCase())), (columns.find(c => c.key === now.key) ?? columns[0]).of, now.down) }
</script>
{#snippet table(rows: readonly unknown[], columns: Column<never>[], id: (r: never) => string | number, press?: (r: never) => void, says?: string)}<div class="wide"><table>
  <thead><tr>{#each columns as c (c.key)}{@const now = by[list].key === c.key}<th scope="col" aria-sort={now ? (by[list].down ? 'descending' : 'ascending') : 'none'}><button onclick={() => sort(c.key)}>{c.name}{#if now}<Icon name={by[list].down ? 'down' : 'up'} />{/if}</button></th>{/each}</tr></thead>
  <tbody>{#each rows as x (id(x as never))}{@const r = x as never}{@const isOpen = list === 'ones' && open?.n === id(r)}<tr class:open={isOpen}>{#each columns as c, i (c.key)}{@const text = c.show?.(r) ?? String(c.of(r))}{#if i}<td>{text}</td>{:else}<th scope="row">{#if press}<button title={says} aria-expanded={list === 'ones' ? isOpen : undefined} onclick={() => press(r)}>{text}</button>{:else}{text}{/if}</th>{/if}{/each}</tr>
    {#if isOpen && open}<tr class="one"><td colspan={columns.length}><div class="stay"><Flame blocks={timeline(open)} of={open.ms} label="What this request was busy with" />{#if open.status == null}<p class="hint2">Nobody waited for the answer any more, such as after leaving the page.</p>{:else if open.status >= 400}<p class="hint2">It ended with error {open.status}.</p>{/if}{#if fitting(open.request)}<button class="do" onclick={() => { chosen = fitting(open!.request); tests = true }}>Add to a suite</button>{/if}</div></td></tr>{/if}{:else}<tr><td class="none" colspan={columns.length}>{q ? 'Nothing with these words' : 'Nothing yet'}</td></tr>{/each}</tbody>
</table></div>{/snippet}
<div class="sets"><div class="set1" id="s-speed"><div><h3>Measure speed</h3><p>Keeps how long requests and pages take, to find what is slow. It says nothing about what is in your library, stays on this server, and is forgotten when Alcova stops.</p></div><button class="flip" role="switch" aria-checked={on} aria-label="Measure speed" onclick={flip}><i></i></button></div></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<div class="logbar"><div class="seg" role="group" aria-label="What to look at"><button aria-pressed={!tests} onclick={() => (tests = false)}>Measured</button><button aria-pressed={tests} onclick={() => (tests = true)}>Tests</button></div></div>
{#if tests}<SpeedTests add={chosen} added={() => (chosen = null)} />
{:else if !on}<p class="hint2">Switch it on to measure what you do. Tests work either way.</p>
{:else if report}
  <div class="logbar" role="group" aria-label="Measurements"><button class="do" disabled={busy} onclick={read}>Refresh</button><a class="do" href="/api/v1/server/timings?download=true" download="alcova-timings.json">Save</a><button class="do" onclick={startOver}>Start over</button><span class="hint2">Since {clock(report.since)}</span></div>
  <h3>Where the time went</h3>
  <p class="hint2">Wider took longer, all together. What is below was part of what is above. Press one to look closer, and one above it to go back.</p>
  <Flame {blocks} of={flame.ms} label="Where the time went" press={b => (zoom = b.path)} />
  <div class="logbar"><div class="seg" role="group" aria-label="What to list">{#each [['kinds', 'Kinds'], ['ones', 'Recordings'], ['pages', 'Pages']] as const as [k, t] (k)}<button aria-pressed={list === k} onclick={() => (list = k)}>{t}</button>{/each}</div><input type="search" aria-label="Only with" placeholder="Only with…" bind:value={q} autocomplete="off" /></div>
  {#if list === 'kinds'}<p class="hint2">Press one to see its recordings.</p>{@render table(order(report.requests, KINDS), KINDS, (r: Kind) => r.request, (r: Kind) => { q = r.request; list = 'ones' }, 'See its recordings')}
  {:else if list === 'ones'}<p class="hint2">The last 300 requests, and the last 200 that took 0.1 s or more. Press one to see what it was busy with.</p>{@render table(order(ones, ONES), ONES, (r: One) => r.n, show)}
  {:else}<p class="hint2">As browsers saw them, until something shows and until the page and its pictures are complete.</p>{@render table(order(report.pages, PAGES), PAGES, (r: Page) => r.page)}{/if}
{/if}
<style>
  h3 { margin-top: 22px; }
  .set1 h3 { margin-top: 0; }
  .logbar input { border: 0; }
  .wide { container-type: inline-size; overflow-x: auto; margin-top: 8px; }
  /* The table can be wider than the screen; what belongs to one row isn't. */
  .stay { position: sticky; left: 0; width: 100cqw; }
  table { width: 100%; border-collapse: collapse; font-size: 14px; font-variant-numeric: tabular-nums; }
  :is(th, td) { padding: 0 8px; border-bottom: 1px solid var(--line); text-align: right; font-weight: 500; white-space: nowrap; }
  tbody :is(th, td) { height: 40px; }
  :is(th, td):first-child { padding-left: 0; text-align: left; }
  tbody th { min-width: 190px; overflow-wrap: anywhere; white-space: normal; }
  tbody th button { width: 100%; min-height: 40px; overflow-wrap: anywhere; text-align: left; }
  thead button { display: inline-flex; align-items: center; gap: 3px; min-height: 40px; color: var(--dim); font-weight: 600; }
  thead :global(svg) { width: 14px; height: 14px; }
  :is(thead, tbody th) button:hover { color: var(--accent); }
  .open :is(th, td) { border-bottom: 0; }
  .one td, td.none { padding: 6px 0 14px; white-space: normal; text-align: left; }
  td.none { color: var(--dim); }
</style>
