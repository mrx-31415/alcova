<script lang="ts">
  import { untrack } from 'svelte'
  import { saving } from './lib/saving.svelte'
  import { api } from './lib/api'
  import { blank, filled, parts, question, switchedOff, type Choice, type View } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { trouble as why, type Trouble } from './lib/trouble'
  import Petals from './Petals.svelte'
  import Venn, { type Circle } from './Venn.svelte'
  import { against, inside, long, place, tightest, weigh } from './lib/weigh'
  /** The whole filter as a list, where each part can be switched off for a moment to see what changes. Nothing here is saved. */
  let { total, trouble }: { total: number | null; trouble: Trouble | null } = $props()
  const sets = $derived(app.view.sets.filter(s => parts(s).length)), off = $derived(sets.reduce((n, s) => n + switchedOff(s).length, 0))
  const what = $derived(app.page === 'moments' ? ['moment', 'moments'] : ['scene', 'scenes'])
  // What each part does by itself and what there would be without it, counted by the server a few at a time.
  type Bar = { at: string; top: boolean; alone: number; more?: number }
  let bars = $state<Record<string, Bar>>({}), now = $state(0), most = $state(0)
  const known = new Map<string, Promise<number>>()
  const tight = $derived(tightest(Object.values(bars))), several = $derived(Object.values(bars).filter(b => b.top && b.more != null))
  const stuck = $derived(!now && several.length > 1 && several.every(b => !b.more))
  // Two or three parts are drawn too, also while one of them is off, so that it doesn't come and go. What is off is as it was counted, never ahead of the numbers. More can't be told apart as circles.
  type Count = { alone: number; more?: number }
  const drawn = (all: { name: string; off: boolean; bar?: Count }[]): Circle[] | null => (all.length === 2 || all.length === 3 ? all.map(({ name, off, bar }) => ({ name, off: bar ? bar.more == null : off, alone: bar?.alone, more: bar?.more })) : null)
  const named = (s: Choice, bar: (key: string) => Count | undefined) => parts(s).map(p => ({ name: (p.not ? 'Not ' : '') + p.text, off: !!p.off || (!!p.group && !filled(p.group)), bar: bar(p.key) }))
  // Each group by itself: what its parts share, and each of them.
  let groups = $state<Record<string, { now: number; of: Record<string, Count> }>>({})
  const circles = $derived.by(() => {
    if (sets.length > 1) return null
    const s = sets[0], at = s && String(app.view.sets.indexOf(s)), q = app.view.q.trim()
    const all = [...(s ? named(s, key => bars[at + '/' + key]) : []), ...(q ? [{ name: `“${q}”`, off: false, bar: bars.q }] : [])]
    if (all.length < 4) return drawn(all)
    // More than this can't be read as circles, so there the others are one.
    if (all.length <= 7) return all.map(({ name, off, bar }) => ({ name, off: bar ? bar.more == null : off, alone: bar?.alone, more: bar?.more }))
    // There from the start, so that nothing below moves when the numbers come.
    if (all.filter(p => !p.off).length < 2) return null
    const counted = all.flatMap(p => (p.bar ? [{ name: p.name, ...p.bar }] : [])), it = counted.length === all.length ? against(counted, now) : null
    return [{ name: it?.one.name ?? '', off: !it, alone: it?.one.alone, more: it?.one.more }, { name: 'Everything else', off: !it, ...it?.rest }]
  })
  function count(path: string, v: View) {
    const { filter, q } = question(v), key = JSON.stringify([path, filter, q]), old = known.get(key)
    if (old) return old
    const n = api.post<{ total: number }>(path, { filter, q, limit: 0 }).then(r => r.total)
    known.set(key, n); n.catch(() => known.delete(key))
    return n
  }
  $effect(() => {
    const v = $state.snapshot(app.view) as View, path = app.page === 'moments' ? '/moments/query' : '/scenes/query'
    let over = false
    // A count that got lost on the way is asked for again, less and less often. Those that came are kept.
    let t = 0
    const read = async (wait = 500) => {
      const all = weigh(v), next: Record<string, Bar> = {}
      try {
        const [here, every] = await Promise.all([count(path, v), count(path, blank())])
        const work = all.values(), hand = async () => { for (const w of work) { if (over) return; const [alone, rest] = await Promise.all([count(path, w.alone), w.without && count(path, w.without)]); next[w.at] = { at: w.at, top: w.top, alone, ...(rest != null ? { more: rest - here } : {}) } } }
        const sums: typeof groups = {}
        await Promise.all([hand(), hand()])
        for (const g of inside(v)) {
          if (over) return
          const shared = await count(path, g.whole), of = await Promise.all(g.parts.map(async p => { const [alone, rest] = await Promise.all([count(path, p.alone), p.without && count(path, p.without)]); return [p.key, { alone, ...(rest != null ? { more: rest - shared } : {}) }] as const }))
          sums[g.at] = { now: shared, of: Object.fromEntries(of) }
        }
        if (!over) { bars = next; groups = sums; now = here; most = every }
      } catch (e) {
        if (over) return
        // The line above says what went wrong. Asking again doesn't help a filter that is wrong.
        bars = {}; groups = {}
        if (!why(e).wrong) t = window.setTimeout(() => read(Math.min(wait * 2, 15_000)), wait)
      }
    }
    t = window.setTimeout(read, untrack(() => Object.keys(bars).length) ? 200 : 0)
    return () => { over = true; clearTimeout(t) }
  })
</script>
{#snippet bar(at: string)}{@const b = bars[at]}
  <!-- There before its numbers are, so that nothing below moves when they come. -->
  <div class="bar" class:tight={tight === at}><span class="len1" aria-hidden="true">{#if b}<i style:width="{100 * long(b.alone, most)}%"></i><b style:left="{100 * long(now, most)}%"></b>{/if}</span>
    <small>{#if b}{num(b.alone)} alone{#if b.more != null}, <span class="more">{b.more < 0 ? '−' : '+'}{num(Math.abs(b.more))} without it</span>{/if}{/if}</small></div>
{/snippet}
{#snippet list(s: Choice, dim: boolean, at: string)}
  <div class="wl" role="list">{#each parts(s) as p, i (p.key)}
    <div role="listitem" class:off={p.off || dim}>
      <label class="tick"><input type="checkbox" checked={!p.off} onchange={() => { p.turn!(); app.changed() }} aria-label={`${p.not ? 'Not ' : ''}${p.text}`} /><span class="word">{#if i}<small>{s.mode === 'any' ? 'or' : 'and'}</small>{/if} {#if p.not}<b>not</b>{' '}{/if}{p.group ? (p.group.mode === 'any' ? 'any of' : 'all of') : p.text}</span></label>
      {#if p.wrong && !p.off}<p class="back1">{p.wrong}</p>{/if}
      {@render bar(place(at, p))}
      {#if p.group}{@const of = drawn(named(p.group, key => groups[place(at, p)]?.of[key]))}{#if of}<div class="own1" class:faded={p.off || dim}><small>The group by itself, without the rest of the filter</small><Venn group {of} now={groups[place(at, p)]?.now ?? 0} any={p.group.mode === 'any'} not={!!p.group.not} fits={bars[place(at, p)]?.alone} /></div>{/if}{/if}
      {#if p.group}{@render list(p.group, dim || !!p.off, place(at, p))}{/if}
    </div>{/each}</div>
{/snippet}
<div class="why" role="region" aria-label="What each part does">
  <div class="whead"><h4>Switch parts off</h4><button class="addor" onclick={() => app.explain(false)}>Done</button></div>
  <p class="wsay" class:bad={trouble} role="status">{#if trouble}{trouble.wrong ? 'The server can’t use this filter' : 'The server couldn’t be asked'}: {trouble.text}{:else if total == null || saving.away}Counting…{:else if total}{num(total)} {what[total === 1 ? 0 : 1]} fit{total === 1 ? 's' : ''}{off ? `, with ${off === 1 ? 'one part' : off + ' parts'} off` : ''}{:else}Nothing fits{off ? `, also with ${off === 1 ? 'one part' : off + ' parts'} off` : ''}{/if}</p>
  {#if circles && circles.length > 3}<Petals of={circles} {now} />{:else if circles}<Venn of={circles} {now} />{/if}
  {#each sets as s, i (s)}{#if i}<small class="or1">or else</small>{/if}{@render list(s, false, String(app.view.sets.indexOf(s)))}{/each}
  {#if app.view.q}<p class="hint2">The search counts too: “<span class="word">{app.view.q}</span>”.</p>{@render bar('q')}{/if}
  <!-- Both are always there, on top of each other, so that nothing below moves when the other one is shown. -->
  <div class="hint2 scale"><p class:away={stuck}>A bar shows how many fit that part alone, on a scale where small numbers can still be seen. The line is what fits now. If one is coloured, it limits the most.</p><p class:away={!stuck}>No single part is the cause. Switch off two or more.</p></div>
  <p class="hint2">Only for looking: Done switches everything on again, and a saved filter stays as it is.</p>
</div>
<style>
  .why { margin: 10px 0; padding: 8px 12px 10px; border: 1px solid var(--accent); border-radius: calc(12px * var(--rs)); }
  .whead { display: flex; align-items: center; justify-content: space-between; } .whead h4 { margin: 0; }
  .wsay { margin-bottom: 4px; font-weight: 600; } .bad, .back1 { color: var(--bad); }
  .wl .wl { margin-left: 9px; padding-left: 16px; border-left: 2px solid var(--line); }
  .tick { min-height: 36px; padding: 0; } .word { overflow-wrap: anywhere; }
  .off > .tick .word { text-decoration: line-through; color: var(--dim); }
  .bar { margin: -4px 0 8px 30px; } .off > .bar { opacity: .55; }
  .len1 { position: relative; display: block; height: 8px; margin-bottom: 3px; border-radius: 4px; background: var(--up); }
  .len1 i { display: block; height: 100%; min-width: 2px; border-radius: 4px; background: var(--dim); transition: width .25s; }
  .len1 b { position: absolute; top: -3px; width: 2px; height: 14px; margin-left: -1px; background: var(--ink); transition: left .25s; }
  .bar small { display: block; min-height: 1.5em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tight .len1 i { background: var(--accent); } .tight .more { color: var(--ink); font-weight: 700; } .scale { display: grid; } .scale p { grid-area: 1 / 1; } .scale .away { visibility: hidden; }
  @media (prefers-reduced-motion: reduce) { .len1 :is(i, b) { transition: none; } }
  .own1 { margin-left: 30px; } .own1 small { display: block; margin-bottom: 2px; } .faded { opacity: .55; }
  .back1 { margin: 0 0 4px 30px; font-size: 13.5px; } .or1 { display: block; margin-top: 6px; font-weight: 600; }
  small { color: var(--dim); } .hint2 { margin-top: 6px; }
  @media (pointer: coarse) { .tick { min-height: 44px; } }
</style>
