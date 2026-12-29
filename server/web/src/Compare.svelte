<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { api } from './lib/api'
  import { again, picture, word } from './lib/answering'
  import { sorted, SIDES, type Panel, type Shot, type Sorted } from './lib/exam'
  import { time } from './lib/format'
  import type { Block } from './lib/screens'
  /** Someone says which of two things that look alike is in pictures a plugin chose, and whether what tells them apart can be seen.
   * Why a picture is there isn't told. The answers show where the plugin goes wrong, and it learns nothing from them. */
  let { plugin, ask, run, panel, name, other, put }: { plugin: string; ask: NonNullable<Extract<Block, { block: 'exam' }>['ask']['compare']>; run: number; panel: Panel; name: string; other: string; put: (p: Panel) => void } = $props()
  const signs = $derived(panel.signs), said = $derived({ target: name, peer: other, both: 'Both', neither: 'Neither', unsure: 'Can’t tell' })
  const seen = $derived({ target: signs?.target || `What makes it ${name}`, peer: signs?.peer || `What makes it ${other}`, both: 'Both', neither: 'Neither', unsure: 'Can’t tell' })
  let queue = $state.raw<Shot[]>([]), answer = $state(''), evidence = $state(''), shown = $state(''), broken = $state(''), busy = $state(false), wrong = $state(''), result = $state.raw<Sorted | null>(null), gone = false
  const shot = $derived(queue[0]), src = $derived(shot ? picture(shot) : ''), ready = $derived(!!shot && (shown === src || broken === src)), ahead = $derived(ready ? queue.slice(1, 3).map(picture) : [])
  $effect(() => { void src; untrack(() => { answer = evidence = '' }) })
  const post = <T,>(what: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${what}`, input)
  /** The same again until it arrives, so a lost reply counts once. */
  async function surely<T>(what: string, input: object): Promise<T> {
    const all = { request: word(), run, ...input }
    for (;;) try { const r = await post<T>(what, all); wrong = ''; return r } catch (e) { if (gone || !again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; await new Promise(r => setTimeout(r, 4000)); if (gone) throw e }
  }
  async function next() { const r = await post<{ items: Shot[] }>(ask.next, { run }); if (!gone) queue = r.items }
  async function press(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { if (!gone) wrong = (e as Error).message } finally { busy = false } }
  const read = () => press(async () => { if (panel.state === 'done') result = await post<Sorted>(ask.result, { run }); else await next() })
  onMount(() => { read(); return () => (gone = true) })
  // Both questions are in one place, so that nobody has to scroll. A second tap on the same spot was meant for the first.
  const TWICE = 350
  let given = -Infinity
  function say(side: string) {
    if (busy || !ready || performance.now() - given < TWICE) return
    given = performance.now()
    if (!answer) { answer = side; return }
    evidence = side
    press(async () => {
      const p = await surely<Panel>(ask.answer, { item: shot.item, answer, evidence }); if (gone) return
      put(p); queue = queue.slice(1)
      if (p.state === 'done') result = await post<Sorted>(ask.result, { run }); else if (queue.length < 2) await next()
    })
  }
  const undo = () => answer ? (answer = '') : press(async () => { put(await surely<Panel>(ask.undo, { done: panel.done })); await next(); answer = evidence = '' })
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || result || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open]')) return
    const i = '12345'.indexOf(e.key)
    if (i >= 0) say(SIDES[i]); else if (e.key === 'z' && (answer || panel.done)) undo(); else return
    e.preventDefault()
  }
</script>

<svelte:window onkeydown={key} />
<section class="cmp1" aria-label="Compare">
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if result}
    <h2>What you saw</h2>{#each sorted(result, name, other) as t (t)}<p>{t}</p>{/each}<p class="dim2">It learns nothing from these answers. They show what to change.</p>
  {:else}
    <div class="top2"><h2>{name} or {other}?</h2><p role="status">{Math.min(panel.done + 1, panel.total)} of {panel.total}</p></div>
    <i class="meter" aria-hidden="true"><i style:width="{(panel.done / Math.max(1, panel.total)) * 100}%"></i></i>
    <div class="pic2" class:ready={shown === src}>{#if shot}{#key src}<img {src} alt="The scene at {time(shot.at)}" onload={() => (shown = src)} onerror={() => (broken = src)} />{/key}{#if broken === src}<p>This picture can’t be shown. Say you can’t tell to go on.</p>{/if}{/if}</div>
    {#each ahead as a (a)}<img class="ahead2" src={a} alt="" />{/each}
    {@const names = (answer ? seen : said) as Record<string, string>}
    <div class="says2" role="group" aria-labelledby="ask2"><h3 id="ask2">{answer ? `${(said as Record<string, string>)[answer]}. What can you see that shows it?` : 'What is in this picture?'}</h3>
      <div>{#each SIDES as s, i (s)}<button class="do" aria-pressed={answer ? evidence === s : undefined} disabled={!ready || busy} onclick={() => say(s)}>{names[s]}<kbd aria-hidden="true">{i + 1}</kbd></button>{/each}</div>
      <button class="do" disabled={(!answer && !panel.done) || busy} onclick={undo}>Undo<kbd aria-hidden="true">Z</kbd></button></div>
  {/if}
</section>

<style>
  .cmp1 { display: grid; gap: 12px; justify-items: start; max-width: 1100px; } h2 { margin: 0; font-size: 20px; } h3 { margin: 0; font-size: 15px; } .meter, .top2, .says2 { width: 100%; }
  .top2 { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; } .top2 p, .dim2 { color: var(--dim); } .dim2 { font-size: 14px; }
  .pic2 { display: grid; place-items: center; width: 100%; height: min(46dvh, 62vw); overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); } .pic2 img { grid-area: 1/1; width: 100%; height: 100%; object-fit: contain; opacity: 0; } .pic2.ready img { opacity: 1; } .pic2 p { grid-area: 1/1; padding: 16px; text-align: center; }
  .ahead2 { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .says2 { position: sticky; z-index: 14; bottom: 0; display: grid; gap: 8px; justify-items: start; padding: 10px 0; background: var(--bg); } .says2 > div { display: grid; width: 100%; grid-template-columns: repeat(6, 1fr); gap: 8px; } .says2 .do { min-height: 48px; touch-action: manipulation; user-select: none; -webkit-user-select: none; } .says2 > div .do { grid-column: span 2; } .says2 > div .do:nth-child(-n+2) { grid-column: span 3; } .says2 [aria-pressed=true] { background: var(--accent); color: var(--on); opacity: 1; }
  kbd { display: none; margin-left: 8px; color: inherit; opacity: .7; font: inherit; font-size: 13px; } @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } .says2 > div { grid-template-columns: repeat(5, 1fr); } .says2 > div .do, .says2 > div .do:nth-child(-n+2) { grid-column: auto; } }
  @media (max-width: 760px) { .says2 { bottom: calc(76px + env(safe-area-inset-bottom)); } .pic2 { height: min(40dvh, 58vw); } }
</style>
