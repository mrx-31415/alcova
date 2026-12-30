<script lang="ts">
  import { uncovered } from './lib/uncovered'
  import { onMount, untrack } from 'svelte'
  import { api } from './lib/api'
  import { again, picture, word } from './lib/answering'
  import { counted, sorted, SIDES, type Shot, type Side, type Sorted } from './lib/exam'
  import { time } from './lib/format'
    /** Someone says which of two things that look alike is in pictures a plugin chose.
   * Why a picture is there isn't told. In a comparison the answers only show where the plugin goes wrong. With `about` they are answers like any other. */
  type Far = { done: number; total: number; state: string; signs?: object }
  let { plugin, ask, of, panel, name, other, about, put }: { plugin: string; ask: { next: string; answer: string; undo: string; result: string }; /** What every request says it is about */ of: object; panel: Far; name: string; other: string; /** It learns from this, so what the two mean stays in view */ about?: { target: string; peer: string }; put: (p: any) => void } = $props()
  const said = $derived({ target: name, peer: other, both: 'Both', neither: 'Neither', unsure: 'Can’t tell' }), sign = $derived(panel.signs as Record<string, string> | undefined)
  let queue = $state.raw<Shot[]>([]), answer = $state(''), shown = $state(''), broken = $state(''), busy = $state(false), wrong = $state(''), result = $state.raw<string[] | null>(null), gone = false
  const shot = $derived(queue[0]), src = $derived(shot ? picture(shot) : ''), ready = $derived(!!shot && (shown === src || broken === src)), ahead = $derived(ready ? queue.slice(1, 3).map(picture) : [])
  $effect(() => { void src; untrack(() => { answer = '' }) })
  const post = <T,>(what: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${what}`, input)
  /** The same again until it arrives, so a lost reply counts once. */
  async function surely<T>(what: string, input: object): Promise<T> {
    const all = { request: word(), ...of, ...input }
    for (;;) try { const r = await post<T>(what, all); wrong = ''; return r } catch (e) { if (gone || !again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; await new Promise(r => setTimeout(r, 4000)); if (gone) throw e }
  }
  async function next() { const r = await post<{ items: Shot[] }>(ask.next, of); if (!gone) queue = r.items }
  async function press(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { if (!gone) wrong = (e as Error).message } finally { busy = false } }
  const show = async () => { result = about ? counted(await post<Record<Side, number>>(ask.result, of), name, other) : sorted(await post<Sorted>(ask.result, of), name, other) }
  const read = () => press(async () => { if (panel.state === 'done') await show(); else await next() })
  onMount(() => { read(); return () => (gone = true) })
  // A second tap on the same spot was meant for the picture before.
  const TWICE = 350
  let given = -Infinity
  function say(side: string) {
    if (busy || !ready || performance.now() - given < TWICE) return
    given = performance.now(); answer = side
    press(async () => {
      const p = await surely<Far>(ask.answer, { item: shot.item, answer }); if (gone) return
      put(p); queue = queue.slice(1)
      if (p.state === 'done') await show(); else if (queue.length < 2) await next()
    })
  }
  const undo = () => press(async () => { put(await surely<Far>(ask.undo, { done: panel.done })); result = null; await next(); answer = '' })
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || (result && !(about && e.key === 'z')) || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open]')) return
    const i = '12345'.indexOf(e.key)
    if (i >= 0) say(SIDES[i]); else if (e.key === 'z' && panel.done) undo(); else return
    e.preventDefault()
  }
</script>

<svelte:window onkeydown={key} />
<section class="cmp1" aria-label="Compare">
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if result}
    <h2>{about ? 'What you said' : 'What you saw'}</h2>{#each result as t (t)}<p>{t}</p>{/each}<p class="dim2">{about ? `These are answers like any other. It uses them when it learns again.` : 'It learns nothing from these answers. They show what to change.'}</p>
    {#if about}<button class="do" disabled={busy} onclick={undo}>Undo the last<kbd aria-hidden="true">Z</kbd></button>{/if}
  {:else}
    <div class="top2"><h2>{name} or {other}?</h2><p role="status">{Math.min(panel.done + 1, panel.total)} of {panel.total}</p></div>
    <i class="meter" aria-hidden="true"><i style:width="{(panel.done / Math.max(1, panel.total)) * 100}%"></i></i>
    {#if about && (about.target || about.peer)}<dl class="mean2">{#each [[name, about.target], [other, about.peer]] as [n, t] (n)}{#if t}<div><dt>{n}</dt><dd>{t}</dd></div>{/if}{/each}</dl>{/if}
    <div class="pic2" {@attach uncovered} class:ready={shown === src}>{#if shot}{#key src}<img {src} alt="The scene at {time(shot.at)}" onload={() => (shown = src)} onerror={() => (broken = src)} />{/key}{#if broken === src}<p>This picture can’t be shown. Say you can’t tell to go on.</p>{/if}{/if}</div>
    {#each ahead as a (a)}<img class="ahead2" src={a} alt="" />{/each}
    <div class="says2" data-bar role="group" aria-labelledby="ask2"><h3 id="ask2">What is in this picture?</h3>
      <div>{#each SIDES as s, i (s)}<button class="do" aria-pressed={answer === s} disabled={!ready || busy} onclick={() => say(s)}><span>{said[s]}{#if sign?.[s]}<small>{sign[s]}</small>{/if}</span><kbd aria-hidden="true">{i + 1}</kbd></button>{/each}</div>
      <button class="do" disabled={!panel.done || busy} onclick={undo}>Undo<kbd aria-hidden="true">Z</kbd></button></div>
  {/if}
</section>

<style>
  .cmp1 { display: grid; gap: 12px; justify-items: start; max-width: 1100px; } h2 { margin: 0; font-size: 20px; } h3 { margin: 0; font-size: 15px; } .meter, .top2, .says2 { width: 100%; }
  .top2 { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; } .top2 p, .dim2 { color: var(--dim); } .dim2 { font-size: 14px; }
  .pic2 { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); place-items: center; width: 100%; height: min(46dvh, 62vw); overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); } .pic2 img { grid-area: 1/1; width: 100%; height: 100%; object-fit: contain; opacity: 0; } .pic2.ready img { opacity: 1; } .pic2 p { grid-area: 1/1; padding: 16px; text-align: center; }
  .mean2 { display: grid; width: 100%; grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr)); gap: 8px 20px; margin: 0; color: var(--dim); font-size: 14px; } .mean2 dt { color: var(--ink); font-weight: 600; } .mean2 dd { margin: 0; }
  .ahead2 { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .says2 { position: sticky; z-index: 14; bottom: 0; display: grid; gap: 8px; justify-items: start; padding: 10px 0; background: var(--bg); } .says2 > div { display: grid; width: 100%; grid-template-columns: repeat(6, 1fr); gap: 8px; } .says2 .do { min-height: 48px; touch-action: manipulation; user-select: none; -webkit-user-select: none; } .says2 > div .do { grid-column: span 2; } .says2 > div .do:nth-child(-n+2) { grid-column: span 3; } .says2 [aria-pressed=true] { background: var(--accent); color: var(--on); opacity: 1; }
  .says2 small { display: block; opacity: .75; font-size: 13px; font-weight: 500; }
  kbd { display: none; margin-left: 8px; color: inherit; opacity: .7; font: inherit; font-size: 13px; } @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } .says2 > div { grid-template-columns: repeat(5, 1fr); } .says2 > div .do, .says2 > div .do:nth-child(-n+2) { grid-column: auto; } }
  @media (max-width: 760px) { .says2 { bottom: calc(76px + env(safe-area-inset-bottom)); } .pic2 { height: min(40dvh, 58vw); } }
</style>
