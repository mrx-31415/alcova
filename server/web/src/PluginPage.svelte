<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { known, ask, since } from './lib/pages'
  import { ago, day, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import SceneCard from './SceneCard.svelte'
  /** A page a plugin made: it gave data, and everything seen here is drawn by Alcova. */
  let { plugin, id }: { plugin: string; id: string } = $props()
  type Shown = Schemas['ShownPage']
  type Block = Schemas['PageBlock']
  type Lines = Extract<Block, { block: 'lines' }>
  type Unit = Schemas['PageUnit']
  let shown = $state.raw<Shown | null>(null), wrong = $state(''), gone = $state(false), turn = 0
  const path = $derived(`/me/pages/${plugin}/${id}`)
  async function read() {
    const mine = ++turn, at = path
    try { const s = await ask<Shown>(at); if (mine === turn) { shown = s; wrong = ''; gone = false } }
    catch (e) { if (mine !== turn) return; if ((e as { status?: number }).status === 404) { gone = true; shown = null } else wrong = (e as Error).message }
  }
  $effect(() => { const at = path; untrack(() => { shown = known<Shown>(at) ?? null; gone = false; point = null; read() }) })
  const changed = since(() => app.revision)
  $effect(() => { void app.revision; untrack(() => { if (changed()) { read(); app.morePages().catch(() => {}) } }) })
  const others = $derived((app.me?.pages ?? []).filter(p => p.plugin === plugin))
  const cards = $derived(new Map(shown?.scenes.map(s => [s.id, s])))

  const say = (v: number, u: Unit) => (u === 'share' ? (v >= 0.1 || !v ? `${Math.round(v * 100)}%` : `${(v * 100).toFixed(1)}%`) : u === 'date' ? day(new Date(v * 1000).toISOString()) : num(v))
  const top = (all: (number | null)[]) => Math.max(...all.map(v => v ?? 0)) || 1
  /** A line in parts, as there are gaps where it can't tell. In a box of 100 by 30, as wide as there is room. */
  function parts(values: (number | null)[], most: number) {
    const x = (i: number) => (values.length > 1 ? (100 * i) / (values.length - 1) : 50), y = (v: number) => 28 - (26 * v) / most, all: [number, number][][] = []
    values.forEach((v, i) => { if (v == null) return; if (i && values[i - 1] != null) all.at(-1)!.push([x(i), y(v)]); else all.push([[x(i), y(v)]]) })
    return all.map(p => ({ line: 'M' + p.map(q => q.join(' ')).join('L') + (p.length > 1 ? '' : 'h.01'), area: p.length > 1 ? `M${p[0][0]} 28L${p.map(q => q.join(' ')).join('L')}L${p.at(-1)![0]} 28Z` : '' }))
  }
  /** The point that is looked at, in all lines of one block at once, so they can be compared. */
  let point = $state.raw<{ of: Lines; i: number } | null>(null)
  function look(e: PointerEvent, b: Lines) {
    const r = (e.currentTarget as Element).getBoundingClientRect(), n = b.points.length
    point = { of: b, i: Math.min(n - 1, Math.max(0, Math.round(((e.clientX - r.left) / (r.width || 1)) * (n - 1)))) }
  }
  function step(e: KeyboardEvent, b: Lines) {
    const by = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    if (!by) return
    e.preventDefault(); e.stopPropagation(); const n = b.points.length
    point = { of: b, i: Math.min(n - 1, Math.max(0, (point?.of === b ? point.i : n) + by)) }
  }
  const spoken = (b: Lines, r: Lines['rows'][number]) => r.values.map((v, i) => `${b.points[i]}: ${v == null ? 'can’t tell' : say(v, b.unit)}`).join(', ')
</script>

{#snippet who(r: { thing?: Schemas['PageThing'] | null; label?: string })}
  {#if r.thing}<a class="ptn" href="#/{r.thing.kind}/{r.thing.id}">{r.thing.name}</a>{:else}<span class="ptn">{r.label}</span>{/if}
{/snippet}

{#snippet draw(b: Block)}
  {#if b.block === 'text'}<p class="said">{b.text}</p>
  {:else if b.block === 'numbers'}<dl class="nums">{#each b.numbers as n (n.label)}<div><dt>{n.label}</dt><dd>{say(n.value, n.unit)}</dd></div>{/each}</dl>
  {:else if b.block === 'bars'}
    {@const most = top(b.rows.flatMap(r => r.values))}
    {#if b.series.length > 1}<p class="key" aria-hidden="true">{#each b.series as s, i (i)}<span><i class:second={i > 0}></i>{s}</span>{/each}</p>{/if}
    <ul class="bars">{#each b.rows as r, n (n)}<li>
      <span class="pgn">{@render who(r)}{#if r.note}<small>{r.note}</small>{/if}</span>
      {#each r.values as v, i (i)}<span class="bar"><span class="room" aria-hidden="true"><i class:second={i > 0} style="width:{(100 * v) / most}%"></i></span><b>{#if b.series.length > 1}<span class="sr">{`${b.series[i]}: `}</span>{/if}{say(v, b.unit)}</b></span>{/each}
    </li>{/each}</ul>
  {:else if b.block === 'lines'}
    {@const most = top(b.rows.flatMap(r => r.values))}{@const at = point?.of === b ? point.i : null}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="lines2" role="group" aria-label="Lines. Left and right go through the points" tabindex="0" onkeydown={e => step(e, b)} onblur={() => (point = null)}>
      <p class="when" aria-live="polite">{at == null ? `${b.points[0]}${b.points.length > 1 ? ` to ${b.points.at(-1)}` : ''}` : b.points[at]}</p>
      <ul>{#each b.rows as r, n (n)}{@const v = at == null ? r.value : r.values[at]}<li>
        <span class="pgn">{@render who(r)}{#if r.note}<small>{r.note}</small>{/if}</span>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <span class="plot" role="img" aria-label={spoken(b, r)} onpointermove={e => look(e, b)} onpointerdown={e => look(e, b)} onpointerleave={() => (point = null)}>
          <svg viewBox="0 0 100 30" preserveAspectRatio="none">{#each parts(r.values as (number | null)[], most) as p, k (k)}<path class="area" d={p.area} /><path d={p.line} vector-effect="non-scaling-stroke" />{/each}</svg>
          {#if at != null}<i class="cross" style="left:{b.points.length > 1 ? (100 * at) / (b.points.length - 1) : 50}%">{#if v != null}<i class="dot" style="top:{((28 - (26 * v) / most) / 30) * 100}%"></i>{/if}</i>{/if}
        </span>
        <b>{v == null ? (at == null ? '' : '–') : say(v, b.unit)}</b>
      </li>{/each}</ul>
    </div>
  {:else if b.block === 'changes'}
    <ul class="moves">{#each b.rows as r, n (n)}<li class:up={r.to > r.from}><span class="turn" aria-hidden="true">{r.to > r.from ? '↗' : r.to < r.from ? '↘' : '→'}</span>{@render who(r)}<b>{say(r.from, b.unit)} <span aria-hidden="true">→</span><span class="sr">to</span> {say(r.to, b.unit)}</b></li>{/each}</ul>
  {:else if b.block === 'things'}
    <div class="chips2">{#if b.title}<h3>{#if b.tone}<i class={b.tone}></i>{/if}{b.title}</h3>{/if}{#each b.things as r, n (n)}<a class="one" href="#/{r.thing.kind}/{r.thing.id}"><span class="ptn">{r.thing.name}</span>{#if r.note}<small>{r.note}</small>{/if}</a>{/each}</div>
  {:else if b.block === 'scenes'}
    <div class="grid">{#each b.scenes as s (s.id)}{@const card = cards.get(s.id)}{#if card}<div><SceneCard scene={card} />{#if s.note}<p class="note">{s.note}</p>{/if}</div>{/if}{/each}</div>
  {/if}
{/snippet}

<div class="head"><h1>{shown?.page.name ?? others.find(p => p.id === id)?.name ?? ''}</h1>{#if shown}<a class="headb words" href="#/for-you"><Icon name="heart" />{shown.by}</a>{/if}</div>
{#if others.length > 1}<nav class="tabs2" aria-label="Pages">{#each others as p (p.id)}<a href="#/page/{p.plugin}/{p.id}" aria-current={p.id === id ? 'page' : undefined}>{p.name}</a>{/each}</nav>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if gone}<Empty text="This page isn’t there. It may be on its way again after a change." />{/if}
{#if shown}
  {#if shown.page.about}<p class="hint2">{shown.page.about}</p>{/if}
  <div class="page2">{#each shown.page.sections as s, n (n)}
    <section class:wide={s.blocks.some(b => b.block === 'scenes' || b.block === 'numbers')} class:bare={s.blocks.every(b => b.block === 'scenes')} aria-label={s.title || undefined}>
      {#if s.title}<h2>{s.title}</h2>{/if}{#if s.about}<p class="about2">{s.about}</p>{/if}
      {#each s.blocks as b, i (i)}{@render draw(b)}{/each}
    </section>{:else}<Empty text="Nothing on this page right now." />{/each}</div>
  <p class="made2">Made by {shown.by} {ago(shown.at)}. Only you see this.</p>
{/if}

<style>
  .page2 { display: grid; gap: 14px; } @media (min-width: 1000px) { .page2 { grid-template-columns: 1fr 1fr; align-items: start; } .wide { grid-column: 1 / -1; } }
  section { display: grid; gap: 14px; padding: 16px; border-radius: calc(16px * var(--rs)); background: var(--pane); } h2 { margin: 0; font-size: 18px; } h3 { margin: 0; color: var(--dim); font-size: 13px; font-weight: 500; }
  .bare { padding: 4px 0; background: none; } .lines2 { border-radius: calc(6px * var(--rs)); outline-offset: 6px; }
  .about2, .note, .made2 { color: var(--dim); font-size: 13px; } .about2 { margin-top: -10px; } .made2 { margin-top: 20px; } .note { margin-top: 4px; } .said { white-space: pre-line; } .hint2 { margin-bottom: 14px; }
  .tabs2 { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; } .tabs2 a { display: flex; align-items: center; min-height: 40px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--pane); } .tabs2 a[aria-current] { color: var(--accent); font-weight: 600; box-shadow: inset 0 0 0 1px var(--accent); }
  .nums { display: grid; grid-template-columns: repeat(auto-fit, minmax(130px, 1fr)); gap: 12px; margin: 0; } .nums dt { color: var(--dim); font-size: 13px; } .nums dd { margin: 0; font-size: 24px; font-weight: 600; }
  ul { display: grid; gap: 4px; } small { color: var(--dim); font-size: 12px; } li > b, .bar > b { font-weight: 500; font-variant-numeric: tabular-nums; }
  .pgn { display: flex; align-items: baseline; gap: 8px; } .pgn > :global(.ptn) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .pgn small { flex: none; } a.ptn:hover { color: var(--accent); }
  .key { display: flex; flex-wrap: wrap; gap: 6px 16px; color: var(--dim); font-size: 13px; } .key span { display: flex; align-items: center; gap: 6px; } .key i { width: 10px; height: 10px; border-radius: 3px; background: var(--accent); } .key .second, .room .second { background: var(--dim); }
  .bars { gap: 12px; } .bars li { display: grid; gap: 2px; } .bars .pgn { margin-bottom: 2px; } .bar { display: grid; grid-template-columns: 1fr 52px; align-items: center; gap: 10px; font-size: 13px; line-height: 1.1; } .bar b { text-align: right; }
  .room { display: block; } .room i { display: block; min-width: 2px; height: 10px; border-radius: 0 4px 4px 0; background: var(--accent); }
  .lines2 { display: grid; gap: 6px; } .when { color: var(--dim); font-size: 13px; } .lines2 li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) 46px; align-items: center; gap: 12px; min-height: 40px; } .lines2 li b { text-align: right; } .lines2 .pgn { display: grid; gap: 0; }
  .plot { position: relative; height: 34px; cursor: crosshair; touch-action: pan-y; } .plot svg { display: block; width: 100%; height: 100%; overflow: visible; color: var(--accent); stroke-width: 2; border-bottom: 1px solid var(--line); } .plot .area { fill: var(--accent); stroke: none; opacity: .12; }
  .cross { position: absolute; top: 0; bottom: 0; width: 1px; background: var(--dim); pointer-events: none; } .dot { position: absolute; left: 50%; width: 10px; height: 10px; border: 2px solid var(--bg2); border-radius: 50%; background: var(--accent); box-sizing: content-box; translate: -50% -50%; }
  .moves li { display: flex; align-items: center; gap: 10px; min-height: 36px; } .moves li > :global(.ptn) { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .turn { width: 18px; color: var(--dim); font-size: 17px; } .up .turn { color: var(--accent); }
  .chips2 { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .chips2 h3 { display: flex; align-items: center; gap: 6px; flex-basis: 100%; } .chips2 h3 i { width: 8px; height: 8px; border-radius: 50%; background: var(--good); } .chips2 h3 .bad { background: var(--bad); }
  .one { display: flex; align-items: baseline; gap: 6px; max-width: 100%; padding: 8px 12px; border-radius: calc(12px * var(--rs)); background: var(--up); } .one .ptn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .one small { flex: none; } .one:hover { color: var(--accent); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
