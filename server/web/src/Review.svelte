<script lang="ts">
  import { untrack } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { api, type Schemas } from './lib/api'
  import { television } from './lib/arrows'
  import { clock, num } from './lib/format'
  import { around, ending, moved, pictures, score, tight, whole, wider, type Span } from './lib/review'
  import Icon from './Icon.svelte'
  import MomentEditor from './MomentEditor.svelte'
  import ReviewClip from './ReviewClip.svelte'
  /** The moments a plugin isn't sure of, one after the other: each plays by itself, with pictures of what is before and after it. */
  let { scene = null }: { /** Only those of this scene */ scene?: number | null } = $props()
  type One = Schemas['UnsureMoment']
  type Edit = Schemas['MomentEdit']
  type Said = 'yes' | 'no' | 'later'
  let items = $state<One[]>([]), i = $state(0), said = $state<Said[]>([]), total = $state(0), words = $state<Schemas['WordCount'][]>([]), plugin = $state<string | null>(null), label = $state(''), loaded = $state(false), wrong = $state(''), busy = $state(false), run: number | null = null, asked = 0
  let edits = $state<Record<number, Edit>>({}), fixing = $state(false)
  const url = (offset: number) => `/moments/found/unsure?offset=${offset}&limit=24${label ? '&label=' + encodeURIComponent(label) : ''}${scene ? '&scene=' + scene : ''}`
  async function read() {
    const mine = ++asked; wrong = ''
    try { const x = await api.get<Schemas['Unsure']>(url(0)); if (mine !== asked) return; items = x.moments; total = x.total; words = x.words; plugin = x.plugin ?? null; i = 0; said = []; loaded = true } catch (e) { if (mine === asked) wrong = (e as Error).message }
  }
  $effect(() => { untrack(read) })
  let fetching = false
  /** More of them before they are needed. What was answered isn't in the list any more, what was left for later is. */
  async function more() {
    const open = items.length - said.filter(s => s !== 'later').length
    if (fetching || items.length >= total || items.length - i > 8) return
    const mine = asked; fetching = true
    try { const x = await api.get<Schemas['Unsure']>(url(open)); if (mine !== asked) return; const had = new Set(items.map(m => m.moment.id)), fresh = x.moments.filter(m => !had.has(m.moment.id)); items = [...items, ...fresh]; if (!fresh.length) total = items.length } catch { /* the next step asks again */ } finally { fetching = false }
  }
  $effect(() => { void i; void items.length; untrack(more) })

  const cur = $derived<One | undefined>(items[i]), after = $derived<One | undefined>(items[i + 1])
  const length = $derived(cur?.scene.duration ?? null)
  const named = (o: One) => edits[o.moment.id]?.title || o.moment.tag?.name || o.moment.label
  /** While a line is dragged. The moment only changes once it is let go. */
  let drag = $state<{ which: 'start' | 'end'; t: number } | null>(null)
  const saved = $derived(cur ? { seconds: edits[cur.moment.id]?.seconds ?? cur.moment.seconds, end: cur.moment.id in edits ? (edits[cur.moment.id].end ?? null) : (cur.moment.end ?? null) } : { seconds: 0, end: null })
  const now = $derived(drag ? moved(saved, drag.which, drag.t, length) : saved)
  let span = $state<Span>({ from: 0, to: 1 }), go = $state.raw<Span>({ from: 0, to: 5 }), at = $state(0), still = $state(false)
  // Before the next one is drawn, so nothing of the one before is seen with it.
  const id = $derived(cur?.moment.id)
  $effect.pre(() => { if (id == null) return; untrack(() => { drag = null; aimed = null; still = false; span = around(saved, length); watch('start') }) })
  /** All of it plays round and round. To see how it ends it begins shortly before that, once. */
  function watch(which: 'start' | 'end') { still = false; go = { ...whole(saved, length), ...(which === 'end' ? { from: ending(saved) } : {}) }; at = go.from }
  /** From a place on, also before or after the moment, and then all of it again. */
  function from(t: number) { const all = whole(saved, length); still = false; go = { from: t, to: t < all.to ? all.to : span.to }; at = t }
  /** Where the wheel or a touchpad would go. Once there it stays still, so a line can be put exactly there. */
  let aimed = $state<number | null>(null)
  function seek(t: number) { t = Math.round(t * 10) / 10; span = wider(span, t, length); from(t); still = true }
  const draft = (o: One): Edit => edits[o.moment.id] ?? { seconds: o.moment.seconds, end: o.moment.end ?? null, title: null, tags: [o.moment.tag, ...o.moment.more.map(x => x.tag)].flatMap(x => (x ? [x.id] : [])) }
  function put(which: 'start' | 'end', t: number) {
    const m = moved(saved, which, t, length); edits[cur!.moment.id] = { ...draft(cur!), ...m }
    if (tight(span, m, length)) span = around(m, length)
    watch(which)
  }

  // Pictures one after the other, as the video is opened once for all of them, and those of the next moments after that.
  let wide = $state(0)
  const count = $derived(wide < 600 ? 6 : Math.min(10, Math.round(wide / 118)))
  const cells = $derived(pictures(span, count))
  const frame = (s: number, t: number) => `/api/v1/scenes/${s}/frame?at=${t}&exact=true`
  const got = new SvelteSet<string>()
  /** The exact picture, and until it is there the closest one there is, so the row doesn't go blank when it widens. */
  const seen = $derived([...got].filter(u => u.startsWith(`/api/v1/scenes/${cur?.scene.id}/`)).map(u => ({ u, t: +u.split('at=')[1].split('&')[0] })))
  const pic = (t: number) => { const u = frame(cur!.scene.id, t); return got.has(u) ? u : seen.reduce<{ u: string; t: number } | null>((a, b) => (a && Math.abs(a.t - t) <= Math.abs(b.t - t) ? a : b), null)?.u }
  const start = (o: One) => frame(o.scene.id, o.moment.seconds)
  $effect(() => {
    if (!cur || !wide || drag) return
    const urls = [start(cur), ...cells.map(c => frame(cur.scene.id, c.at)), ...items.slice(i + 1, i + 3).flatMap(o => [start(o), ...pictures(around(o.moment, o.scene.duration ?? null), count).map(c => frame(o.scene.id, c.at))])]
    let stop = false
    void untrack(async () => { for (const u of urls) { if (stop) return; if (got.has(u)) continue; const ok = await new Promise(r => { const p = new Image(); p.onload = () => r(true); p.onerror = () => r(false); p.src = u }); if (ok) got.add(u) } })
    return () => { stop = true }
  })

  let bar = $state<HTMLElement>()
  const pct = (t: number) => Math.min(100, Math.max(0, (100 * (t - span.from)) / (span.to - span.from)))
  const spot = (e: PointerEvent) => { const r = bar!.getBoundingClientRect(); return span.from + Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * (span.to - span.from) }
  function down(e: PointerEvent, which: 'start' | 'end') { if (e.button) return; e.preventDefault(); (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); (e.currentTarget as HTMLElement).focus({ preventScroll: true }); drag = { which, t: which === 'end' ? saved.end! : saved.seconds } }
  function up(keep: boolean, which: 'start' | 'end') { if (!drag) return; const was = which === 'end' ? saved.end : saved.seconds, t = drag.t; drag = null; if (keep && t !== was) put(which, t); else watch(which) }
  function nudge(e: KeyboardEvent, which: 'start' | 'end') { const by = { ArrowLeft: -0.5, ArrowRight: 0.5, PageDown: -5, PageUp: 5 }[e.key]; if (by == null || e.ctrlKey || e.metaKey || e.altKey) return; e.preventDefault(); put(which, (which === 'end' ? saved.end! : saved.seconds) + by) }

  async function act(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const answer = (what: Said) => cur && act(async () => {
    const m = cur.moment.id, change = what === 'yes' && edits[m] ? { change: { [m]: $state.snapshot(edits[m]) } } : {}
    if (what !== 'later') { const r = await api.post<Schemas['Answered']>(`/scenes/${cur.scene.id}/found`, { ...(what === 'yes' ? { add: [m] } : { refuse: [m] }), ...change, run }); run = r.run ?? run }
    said[i] = what; i++
  })
  const undo = () => i && act(async () => {
    const o = items[i - 1], was = said[i - 1]
    if (was !== 'later') await api.post(`/scenes/${o.scene.id}/found`, was === 'yes' ? { take_back: [o.moment.id], run } : { reopen: [o.moment.id], run })
    said.length = i - 1; i--
  })
  const n = (what: Said) => said.filter(s => s === what).length
  const right = $derived(score(said.flatMap((s, k) => (s === 'later' ? [] : [{ name: items[k].moment.tag?.name ?? items[k].moment.label, yes: s === 'yes' }]))))
  const KEYS: Record<string, () => unknown> = { y: () => answer('yes'), n: () => answer('no'), l: () => answer('later'), u: undo }
  function key(e: KeyboardEvent) { const f = KEYS[e.key.toLowerCase()]; if (!f || e.ctrlKey || e.metaKey || e.altKey || e.repeat || document.querySelector('dialog[open]') || (e.target as Element).matches?.('input,select,textarea')) return; e.preventDefault(); void f() }
  const out = $derived(scene ? `#/scene/${scene}/found` : '#/results')
  // On a phone the pictures need the room of the menu.
  $effect(() => { if (!cur) return; const d = document.documentElement.dataset; d.walking = ''; return () => { delete d.walking } })
</script>
<svelte:window onkeydown={key} />
<div class="rv">
  <div class="rvtop"><a class="do" href={out}>{scene ? 'Back to the scene' : 'Back to results'}</a>
    {#if cur}<b role="status">{num(i + 1)} of {num(total)}</b>{/if}
    {#if words.length > 1 || label}<select aria-label="Which word" bind:value={label} onchange={read}><option value="">All words</option>{#each words as w (w.label)}<option value={w.label}>{w.tag?.name ?? w.label} ({num(w.n)})</option>{/each}</select>{/if}</div>
  {#if cur}
    <div class="rvsay">{#key named(cur)}<h1>{named(cur)}?</h1>{/key}
      <p>{cur.moment.id in edits ? 'Corrected' : `${Math.round((cur.moment.sure ?? 0) * 100)}% sure`}{#if cur.moment.more.length && !edits[cur.moment.id]} · {cur.moment.more.map(x => x.tag?.name ?? x.label).join(', ')}{/if} · <a href="#/scene/{cur.scene.id}/{Math.max(1, Math.round(saved.seconds))}">{cur.scene.title}</a></p></div>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="rvstage" onclick={() => (still = !still)}>
      {#if got.has(start(cur))}<img src={start(cur)} alt="" />{/if}
      <!-- One video for each scene: the next moment is often in the same one. -->
      {#each after && after.scene.id !== cur.scene.id && !television() ? [cur, after] : [cur] as o (o.scene.id)}
        {#if o === cur}<ReviewClip scene={o.scene.id} live {go} look={drag ? (drag.which === 'end' ? now.end : now.seconds) : null} {still} {length} aim={t => (aimed = t)} {seek} bind:at done={() => watch('start')} />
        {:else}<ReviewClip scene={o.scene.id} live={false} go={whole(o.moment, o.scene.duration ?? null)} length={null} aim={() => {}} seek={() => {}} />{/if}
      {/each}
      {#if still && aimed == null}<div class="rvhere"><button disabled={saved.end != null && at >= saved.end} onclick={e => { e.stopPropagation(); put('start', at) }}>Start here</button><button disabled={at <= saved.seconds} onclick={e => { e.stopPropagation(); put('end', at) }}>End here</button></div>{/if}
      <button class="rvplay" class:still aria-label={still ? 'Play' : 'Pause'} onclick={e => { e.stopPropagation(); still = !still }}><Icon name={still ? 'play' : 'pause'} /></button>
    </div>
    <div class="rvstrip" bind:this={bar} bind:clientWidth={wide} role="group" aria-label="Before, during and after">
      <div class="rvcells">{#each cells as c, k (k)}{@const u = pic(c.at)}<button aria-label="Play from {clock(c.from)}" title={clock(c.from)} class:out={c.at < now.seconds || (now.end != null && c.at > now.end)} onclick={() => from(c.from)}>{#if u}<img src={u} alt="" />{/if}</button>{/each}</div>
      {#if now.end != null}<i class="rvin" style:left="{pct(now.seconds)}%" style:width="{pct(now.end) - pct(now.seconds)}%"></i>{/if}
      {#if !drag}<i class="rvat" style:left="{pct(aimed ?? at)}%"></i>{/if}
      {#each ['start', 'end'] as const as w (w)}{@const t = w === 'end' ? now.end : now.seconds}{#if t != null}
        <span class="rvline at-{w}" role="slider" tabindex="0" aria-label={w === 'end' ? 'End' : 'Start'} aria-valuemin={0} aria-valuemax={length ?? undefined} aria-valuenow={t} aria-valuetext={clock(t)} style:left="{pct(t)}%"
          onpointerdown={e => down(e, w)} onpointermove={e => { if (drag) drag.t = spot(e) }} onpointerup={() => up(true, w)} onpointercancel={() => up(false, w)} onkeydown={e => nudge(e, w)}>{#if drag?.which === w}<em>{clock(t)}</em>{/if}</span>{/if}{/each}
    </div>
    <div class="rvtimes"><button class="do" title="Play from the start" onclick={() => watch('start')}>Start {clock(now.seconds)}</button>{#if now.end != null}<button class="do" title="Play the last seconds" onclick={() => watch('end')}>End {clock(now.end)}</button>{/if}<span></span>
      <button class="lnk" onclick={() => (fixing = true)}>Correct it</button></div>
    <div class="rvact">
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
      <button class="do" title="Key: U" disabled={busy || !i} onclick={undo}>Undo</button><span></span>
      <button class="do" title="Key: N" disabled={busy} onclick={() => answer('no')}>No</button><button class="do" title="Key: L" disabled={busy} onclick={() => answer('later')}>Later</button><button class="do main" title="Key: Y" disabled={busy} onclick={() => answer('yes')}>Yes</button>
    </div>
    {#if fixing}<MomentEditor scene={cur.scene.id} {length} draft={draft(cur)} keep={e => { edits[cur!.moment.id] = e; fixing = false; span = around(e, length); watch('start') }} close={() => (fixing = false)} />{/if}
  {:else if loaded}
    <div class="rvend"><h1>{said.length ? 'That was all' : 'Nothing to go through'}</h1>
      {#if said.length}<p role="status">{num(n('yes'))} added · {num(n('no'))} refused{n('later') ? ` · ${num(n('later'))} left for later` : ''}</p>
        {#if right.length}<h2>How often it was right</h2><ul aria-label="How often it was right">{#each right as w (w.name)}<li><span>{w.name}</span><b>{w.yes} of {w.of}</b></li>{/each}</ul>{/if}
      {:else}<p>{plugin ? `There is nothing ${plugin} isn't sure of.` : 'No plugin that finds moments is on.'}</p>{/if}
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
      <div class="buttons">{#if said.length}<button class="do" disabled={busy} onclick={undo}>Undo</button>{/if}{#if n('later')}<button class="do main" onclick={read}>Go through {n('later') === 1 ? 'it' : 'them'}</button>{/if}<a class="do" class:main={!n('later')} href={out}>Done</a></div></div>
  {:else if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
</div>
<style>
  .rv { max-width: 1080px; margin: 0 auto; }
  .rvtop { display: flex; align-items: center; gap: 14px; margin: 14px 0 8px; } .rvtop b { flex: 1; font-variant-numeric: tabular-nums; } .rvtop select { min-width: 0; max-width: 46%; height: 40px; padding: 0 10px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-weight: 550; } .rvtop select:first-of-type { margin-left: auto; }
  .rvsay { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 14px; margin-bottom: 8px; } .rvsay h1 { font-size: 30px; line-height: 1.2; overflow-wrap: anywhere; animation: rvnew .5s; } .rvsay p { flex: 1 1 200px; min-width: 0; overflow: hidden; color: var(--dim); text-overflow: ellipsis; white-space: nowrap; } .rvsay a { color: inherit; }
  @keyframes rvnew { from { color: var(--accent); } }
  .rvstage { position: relative; height: min(46dvh, calc((100vw - 32px) * .5625)); overflow: hidden; border-radius: calc(14px * var(--rs)); background: #000; cursor: pointer; } .rvstage img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .rvplay { position: absolute; right: 8px; bottom: 8px; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: #0008; color: #fff; opacity: 0; transition: opacity .2s; } .rvplay :global(svg) { width: 20px; height: 20px; } .rvplay.still, .rvstage:hover .rvplay, .rvplay:focus-visible { opacity: 1; }
  .rvhere { position: absolute; left: 10px; bottom: 10px; display: flex; gap: 8px; } .rvhere button { min-height: 40px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: #000b; color: #fff; font-weight: 600; } .rvhere button:hover { background: #fff; color: #000; } .rvhere button:disabled { opacity: .45; pointer-events: none; }
  .rvstrip { position: relative; margin: 26px 10px 10px; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  .rvcells { display: flex; gap: 2px; border-radius: calc(8px * var(--rs)); overflow: hidden; } .rvcells button { flex: 1; min-width: 0; aspect-ratio: 16 / 10; overflow: hidden; background: var(--up); } .rvcells img { display: block; width: 100%; height: 100%; object-fit: cover; } .rvcells .out img { opacity: .42; }
  .rvin { position: absolute; top: -3px; bottom: -3px; border: solid var(--accent); border-width: 3px 0; pointer-events: none; }
  .rvat { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: #fff; box-shadow: 0 0 0 1px #0007; pointer-events: none; }
  .rvline { position: absolute; top: -10px; bottom: -10px; width: 36px; margin-left: -18px; cursor: ew-resize; touch-action: none; } .rvline::before { content: ''; position: absolute; top: 7px; bottom: 7px; left: 15px; width: 6px; border-radius: 3px; background: var(--accent); } .rvline::after { content: ''; position: absolute; top: 50%; left: 9px; width: 18px; height: 26px; margin-top: -13px; border-radius: 9px; background: var(--accent); box-shadow: 0 1px 6px #0008; }
  .rvline.at-start { translate: -3px; } .rvline.at-end { translate: 3px; } .rvline:focus-visible { outline: 0; } .rvline:focus-visible::after { box-shadow: 0 0 0 3px var(--ink); }
  .rvline em { position: absolute; bottom: calc(100% + 1px); left: 50%; translate: -50%; padding: 2px 8px; border-radius: 8px; background: #000c; color: #fff; font-size: 13px; font-style: normal; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; pointer-events: none; }
  .rvtimes { display: flex; align-items: center; gap: 8px; margin: 16px 0; } .rvtimes > span { flex: 1; } .rvtimes .do { padding: 0 14px; font-variant-numeric: tabular-nums; } .rvtimes .lnk { min-height: 44px; }
  .rvact { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .rvact > span { flex: 1; } .rvact .wrong { flex: 1 0 100%; margin: 0; } .rvact .do { min-height: 48px; min-width: 92px; }
  .rvend { display: grid; gap: 12px; justify-items: start; margin-top: 24px; } .rvend p { color: var(--dim); } .rvend h2 { margin-top: 8px; font-size: 17px; } .rvend ul { display: grid; gap: 1px; width: min(420px, 100%); margin: 0; padding: 0; list-style: none; } .rvend li { display: flex; justify-content: space-between; gap: 14px; padding: 8px 0; border-bottom: 1px solid var(--line); overflow-wrap: anywhere; } .rvend li b { white-space: nowrap; font-variant-numeric: tabular-nums; }
  @media (max-width: 760px) { .rv { padding-bottom: 90px; } .rvtop { margin: 8px 0 4px; gap: 10px; } .rvsay h1 { font-size: 25px; } .rvsay p { flex-basis: 100%; } .rvstage { height: clamp(170px, 100dvh - 450px, min(42dvh, (100vw - 24px) * .75)); } .rvcells button { aspect-ratio: 4 / 5; } .rvtop select { height: 44px; }
    .rvact { position: fixed; z-index: 23; left: 12px; right: 12px; bottom: calc(10px + env(safe-area-inset-bottom)); padding: 8px; border-radius: calc(20px * var(--rs)); background: var(--glass); backdrop-filter: blur(var(--blur)) saturate(1.5); box-shadow: inset 0 0 0 1px var(--line), 0 14px 44px #0009; } .rvact > span { display: none; } .rvact .do { flex: 1; min-width: 0; padding: 0 8px; } }
</style>
