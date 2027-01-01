<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { short } from './lib/flame'
  import { across, draw, lately, versions } from './lib/speed-history'
  /** How long each request of a suite took from run to run. `turn` changes when there can be others. */
  let { suite, turn, open }: { suite: number; turn: unknown; open: (run: number) => void } = $props()
  let h = $state.raw<Schemas['SpeedHistory'] | null>(null), wrong = $state(''), kind = $state<boolean | null>(null), picked = $state<number | null>(null)
  $effect(() => {
    void turn
    let on = true
    api.get<Schemas['SpeedHistory']>(`/speed/history?suite=${suite}${kind == null ? '' : '&optimized=' + kind}`).then(r => { if (on) { h = r; picked = null; wrong = '' } }, e => { if (on) wrong = (e as Error).message })
    return () => { on = false }
  })
  const runs = $derived(h?.runs ?? []), at = $derived(picked != null && picked < runs.length ? picked : runs.length - 1), run = $derived(runs[at]), rows = $derived((h?.requests ?? []).filter(l => l.points.length).map(l => ({ l, d: draw(l, runs), by: new Map(l.points.map(p => [p.run, p])) }))), news = $derived(versions(runs))
  const day = (s: number) => new Date(s * 1000).toLocaleDateString([], { day: 'numeric', month: 'short' }), when = (s: number) => new Date(s * 1000).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
  function look(e: PointerEvent) { const b = (e.currentTarget as HTMLElement).getBoundingClientRect(); picked = Math.max(0, Math.min(runs.length - 1, Math.round(((e.clientX - b.left) / b.width) * (runs.length - 1)))) }
  function step(e: KeyboardEvent) {
    if (e.target !== e.currentTarget) return
    const to = at + (e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0)
    if (e.key === 'Enter') { e.preventDefault(); open(run.id) } else if (to !== at && to >= 0 && to < runs.length) { e.preventDefault(); e.stopPropagation(); picked = to }
  }
  const spoken = (l: Schemas['SpeedLine']) => `${short(l.points[0].ms)} at first, ${short(l.points.at(-1)!.ms)} now`
</script>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if h && (runs.length > 1 || h.others)}<section class="overtime" aria-label="Over time">
  <div class="phead"><h3>Over time</h3>{#if h.others || kind != null}<div class="seg" role="group" aria-label="Kind of build">{#each [[true, 'Releases'], [false, 'Development']] as const as [k, t] (t)}<button aria-pressed={h.optimized === k} onclick={() => (kind = k)}>{t}</button>{/each}</div>{/if}</div>
  {#if runs.length < 2}<p class="hint2">There is one run of this kind. Lines come with the next.</p>
  {:else}
    <p class="prun"><span aria-live="polite">{when(run.at)}, {run.version}{run.disturbed ? ', disturbed by other work' : ''}</span><button class="do" onclick={() => open(run.id)}>Open this run</button></p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="pl" role="group" aria-label="Times of each request. Left and right go through the runs" tabindex="0" onkeydown={step}>
      <ul>{#each rows as { l, d, by } (l.asked.name)}{@const p = by.get(run.id)}{@const said = lately(l, runs, day)}<li>
        <span class="pname">{l.asked.name}{#if said}<small>{said}</small>{/if}</span>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <span class="pplot" role="img" aria-label={spoken(l)} onpointermove={look} onpointerdown={look}>
          <svg viewBox="0 0 100 30" preserveAspectRatio="none" aria-hidden="true">{#each news as v (v.i)}<path class="pver" d="M{across(v.i, runs.length)} 0V30" vector-effect="non-scaling-stroke" />{/each}{#if d.limit != null}<path class="plim" d="M0 {d.limit}H100" vector-effect="non-scaling-stroke" />{/if}<path class="parea" d={d.area} /><path d={d.line} vector-effect="non-scaling-stroke" /></svg>
          {#each d.dots as o (o.i)}<i class="pdot {o.kind}" style:left="{o.x}%" style:top="{(100 * o.y) / 30}%"></i>{/each}
          <i class="pcross" style:left="{across(at, runs.length)}%"></i>
        </span>
        <b>{p ? short(p.ms) : '–'}</b>
      </li>{/each}</ul>
    </div>
    <p class="pkey"><span><i class="pdot faster"></i>Clearly faster</span><span><i class="pdot slower"></i>Clearly slower</span>{#if runs.some(r => r.disturbed)}<span><i class="pdot disturbed"></i>Disturbed, not counted</span>{/if}{#if news.length}<span><i class="kv"></i>New version</span>{/if}{#if rows.some(r => r.d.limit != null)}<span><i class="kl"></i>Limit</span>{/if}</p>
    <p class="hint2">Typical times, each line on its own scale from nothing up.{h.runs.length === 50 ? ' The last 50 runs.' : ''}</p>
  {/if}
</section>{/if}
<style>
  .overtime { margin-top: 22px; } .phead { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 14px; } .phead h3 { margin: 0; } .phead .seg button { flex: 1 0 auto; padding: 0 14px; }
  .prun { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 14px; margin: 10px 0 6px; font-variant-numeric: tabular-nums; }
  .pl { border-radius: calc(6px * var(--rs)); outline-offset: 6px; } .pl ul { margin: 0; padding: 0; list-style: none; }
  .pl li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.5fr) 62px; align-items: center; gap: 14px; min-height: 52px; border-bottom: 1px solid var(--line); } .pl b { text-align: right; font-weight: 600; font-variant-numeric: tabular-nums; }
  .pname { overflow-wrap: anywhere; } .pname small { display: block; color: var(--dim); }
  .pplot { position: relative; height: 36px; margin: 0 6px; cursor: crosshair; touch-action: pan-y; } svg { display: block; width: 100%; height: 100%; overflow: visible; fill: none; stroke: var(--accent); stroke-width: 2; stroke-linejoin: round; }
  .parea { fill: var(--accent); stroke: none; opacity: .14; } .pver { stroke: var(--dim); stroke-width: 1; opacity: .5; } .plim { stroke: var(--dim); stroke-width: 1.5; stroke-dasharray: 4 4; }
  .pcross { position: absolute; top: -4px; bottom: -4px; width: 1px; background: var(--ink); opacity: .6; pointer-events: none; }
  .pdot { position: absolute; width: 10px; height: 10px; translate: -50% -50%; border: 2px solid var(--bg2); border-radius: 50%; background: var(--accent); pointer-events: none; }
  .pdot.faster { background: var(--good); } .pdot.slower { border-radius: 2px; background: var(--bad); } .pdot.disturbed { border-color: var(--dim); background: var(--bg2); }
  .pkey { display: flex; flex-wrap: wrap; gap: 4px 16px; margin: 10px 0 0; color: var(--dim); font-size: 13px; } .pkey span { display: inline-flex; align-items: center; gap: 6px; } .pkey .pdot { position: static; translate: none; }
  .kv { width: 1px; height: 14px; background: var(--dim); } .kl { width: 16px; border-top: 2px dashed var(--dim); }
  @media (max-width: 760px) { .pl li { grid-template-columns: minmax(0, 1fr) 62px; gap: 4px 10px; padding: 8px 0; } .pplot { grid-row: 2; grid-column: 1 / -1; } }
</style>
