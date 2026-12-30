<script lang="ts">
  import { untrack } from 'svelte'
  import { api, picture, type Schemas } from './lib/api'
  import { word } from './lib/conditions'
  import { ago, bytes, day, inTrash, lines, num, time, together } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { REASONS } from './lib/unreadable'
  import DoublePeople from './DoublePeople.svelte'
  import Help from './Help.svelte'
  import { demo } from './lib/demo.svelte'
  import { startHelp, tried } from './lib/tour.svelte'
  import Icon from './Icon.svelte'
  /** Files that are there more than once, side by side, and which to keep. Their scenes can become one, and files that can go be moved to the trash, if an administrator turned that on. */
  type Kind = 'same' | 'alike' | 'other_length'
  type Page = Kind | 'extra' | 'trash'
  const KINDS: [Page, string, string, string][] = [
    ['same', 'Same file', 'Exactly the same file, in more than one place.', 'No file is there twice.'],
    ['alike', 'Look alike', 'The pictures look alike and they are as long. Often one video in two qualities.', 'No two videos look alike.'],
    ['other_length', 'Cut or longer', 'The pictures look alike, but one video is clearly shorter: often the same video without its intro, or with a part cut out. Below each you see how much shorter it is. Look before you choose, as nothing is suggested here.', 'No video looks like a shorter or longer version of another.'],
    ['extra', 'Can go', 'Files of a scene that has the same one, or a better one, as well. Nothing here is ever deleted by itself.', 'Nothing can go yet. Make one scene of duplicates first, and what they have too many shows up here.'],
    ['trash', 'Trash', 'Files you moved here. They still take up space, and can go back to where they were, until you empty the trash.', 'The trash is empty.'],
  ]
  type How = 'all' | 'strict' | 'normal' | 'loose'
  const HOW: [How, string, string][] = [['all', 'All', ''], ['strict', 'Strict', 'Only the same pictures.'], ['normal', 'Normal', 'Only those with small differences, such as another quality.'], ['loose', 'Loose', 'Only the least certain ones. Some will be different videos.']], PAGE = 20
  const AMOUNT: Record<How, string> = { all: 'differ=8', strict: 'differ=0', normal: 'differ=4&over=0', loose: 'differ=8&over=4' }
  const sure = (g: Schemas['Group']) => (g.needs === 0 ? 'strict' : g.needs <= 4 ? 'normal' : 'loose')
  /** Performers have a page of their own here. Help is about videos. */
  const people = $derived(!demo.duplicates && app.path[2] === 'performers')
  let pairs = $state<number | null>(null)
  const at = $derived<Page>(KINDS.find(k => k[0] === app.path[2])?.[0] ?? 'same')
  // Help shows an example in place of what is there.
  const kind = $derived<Page>(demo.duplicates?.at ?? at)
  let spare = $state.raw<Schemas['Extra'] | null>(null)
  let binned = $state.raw<Schemas['Trash'] | null>(null), certain = $state(false)
  const extra = $derived(demo.duplicates ? demo.duplicates.extra : spare), trash = $derived(demo.duplicates ? demo.duplicates.trash : binned), emptying = $derived(demo.duplicates?.emptying ?? certain)
  const ask = (on: boolean) => { if (demo.duplicates) demo.duplicates.emptying = on; else certain = on }
  const turn = (to: Page) => { if (demo.duplicates) demo.duplicates.at = to; else location.hash = '#/health/duplicates/' + to }
  /** Scenes that lose their last file when the trash is emptied, of those that go in one time. */
  const alone = $derived(new Set((trash?.files ?? []).slice(0, 1000).filter(f => f.last).map(f => f.scene)).size)
  // Someone who may not change the server hears nothing of the trash.
  const pages = $derived(KINDS.filter(k => k[0] !== 'trash' || kind === 'trash' || trash && (trash.on || trash.files.length)))
  const count = (k: Page) => k === 'extra' ? extra?.files.length : k === 'trash' ? trash?.files.length : got?.[k]
  const plain = $derived(kind === 'extra' || kind === 'trash')
  const bin = () => app.me?.administrator ? api.get<Schemas['Trash']>('/trash') : Promise.resolve(null)
  const say = (n: number, what: string) => `${num(n)} ${n === 1 ? 'file' : 'files'} ${what}`
  /** Moves, puts back or deletes these, and says what didn't work. */
  const send = (path: string, files: number[], what: string, back?: string) => demo.duplicates ? tried() : act(async () => {
    ask(false)
    const r = await api.post<Schemas['Trashed']>(path, { files }), no = r.failed
    if (no.length) problems = no.map(f => `${f.name ? `“${f.name}”` : 'A file'}: ${f.why}.`)
    return r.files.length ? { said: say(r.files.length, what) + (back ? inTrash(r.files.length) : ''), binned: !!back, undo: back ? () => api.post(back, { files: r.files }) : null } : null
  })
  let problems = $state<string[]>([])
  /** Files of what is one scene by now that it doesn't need: it has a better one, or the same one. */
  const spares = (g: Schemas['Group']) => (g.scenes.length === 1 ? extra?.files.filter(x => all(g).includes(x.file.id)) ?? [] : [])
  const others = (g: Schemas['Group'], n: number) => n < all(g).length - 1 ? say(n, '').trim() : n === 1 ? 'the other file' : `the other ${num(n)} files`
  let how = $state<How>('all'), real = $state.raw<Schemas['Duplicates'] | null>(null), wrong = $state(''), busy = $state(false), asked = 0
  async function read(more = false) {
    const mine = ++asked; busy = true
    try {
      const [r, x, t] = await Promise.all([api.get<Schemas['Duplicates']>(`/duplicates?kind=${plain ? 'same' : kind}&${AMOUNT[how]}&limit=${plain ? 0 : PAGE}&offset=${more && real ? real.groups.length : 0}`), api.get<Schemas['Extra']>('/duplicates/extra'), bin()])
      if (mine !== asked) return
      real = more && real ? { ...r, groups: [...real.groups, ...r.groups] } : r; spare = x; binned = t; wrong = ''
    } catch (e) { if (mine === asked) wrong = (e as Error).message } finally { if (mine === asked) busy = false }
  }
  const WHY: Record<Schemas['Why'], string> = { resolution: 'the highest resolution', quality: 'the most detail for its codec', smaller: 'smaller at about the same quality', filled: 'the most filled in', plays: 'the one that plays now', first: 'here first' }
  const all = (g: Schemas['Group']) => g.scenes.flatMap(s => s.files.map(f => f.id))
  let did = $state<{ said: string; /** Something went to the trash */ binned?: boolean; undo: (() => Promise<unknown>) | null } | null>(null)
  const got = $derived(demo.duplicates?.got ?? real), done = $derived(demo.duplicates ? (demo.duplicates.said ? { said: demo.duplicates.said, binned: !!demo.duplicates.trash?.files.length, undo: async () => {} } : null) : did)
  /** Does something, then shows what is left of the list. What was done is said after that, as a shorter list moves the page, and Undo with it. */
  async function act(what: () => Promise<typeof did>) { busy = true; problems = []; wrong = ''; try { const it = await what(); try { await again() } finally { did = it } } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const leave = (files: number[] | null, on: boolean) => act(async () => {
    await api.post('/duplicates/leave', { ...(files ? { files } : {}), leave: on })
    return on && files ? { said: `${num(files.length)} files are left alone`, undo: () => api.post('/duplicates/leave', { files, leave: false }) } : null
  })
  const merge = (g: Schemas['Group']) => demo.duplicates ? tried() : act(async () => {
    const { run } = await api.post<Schemas['ScenesMerged']>('/scenes/merge', { into: g.into, scenes: g.scenes.map(s => s.scene.id).filter(i => i !== g.into), play: g.keep })
    return { said: `${num(g.scenes.length)} scenes are one now: ${stays(g)}`, undo: () => api.post(`/runs/${run}/undo`, {}) }
  })
  const stays = (g: Schemas['Group']) => g.scenes.find(s => s.scene.id === g.into)?.scene.title ?? ''
  const place = (f: Schemas['DuplicateFile']) => [f.library, ...f.folder.split('/').filter(Boolean), f.name].join(' / ')
  const list = $derived(extra?.files.every(f => f.path) ? 'data:text/plain;charset=utf-8,' + encodeURIComponent(extra.files.map(f => f.path + '\n').join('')) : '')
  /** What is shown once more, as many as there were, so that the page stays where it is. */
  async function again() { const n = Math.min(100, Math.max(PAGE, real?.groups.length ?? 0)), mine = ++asked, [r, x, t] = await Promise.all([api.get<Schemas['Duplicates']>(`/duplicates?kind=${plain ? 'same' : kind}&${AMOUNT[how]}&limit=${plain ? 0 : n}`), api.get<Schemas['Extra']>('/duplicates/extra'), bin()]); if (mine === asked) { real = r; spare = x; binned = t } }
  $effect(() => { if (people) return; at; how; untrack(() => { real = real && { ...real, groups: [] }; read() }) })
  $effect(() => untrack(() => { if (!people) api.get<Schemas['Doubles']>('/performers/doubles?limit=0').then(r => (pairs = r.total), () => {}) }))
  const about = $derived(KINDS.find(k => k[0] === kind)!)
  /** How a file compares with the one the others are held against. */
  function compared(g: Schemas['Group'], f: Schemas['DuplicateFile']) {
    const to = g.scenes.flatMap(s => s.files).find(x => x.id === g.against)
    if (!to || f.id === to.id) return []
    if (f.same === to.same) return ['The very same file']
    const by = f.duration && to.duration ? f.duration - to.duration : null
    return [f.apart == null ? '' : f.apart ? `Pictures ${Math.round((1 - f.apart / 64) * 100)} % alike` : 'Same pictures', by == null ? '' : Math.abs(by) < 1 ? 'Same length' : `${time(Math.abs(by))} ${by < 0 ? 'shorter' : 'longer'}`].filter(Boolean)
  }
  const facts = (f: Schemas['DuplicateFile']) => [lines(f.height), time(f.duration), bytes(f.size), f.video_codec && word(f.video_codec), f.bit_rate ? `${(f.bit_rate / 1e6).toFixed(1)} Mbit/s` : null].filter(Boolean) as string[]
</script>
<div class="head"><a class="back" href="#/health"><Icon name="back" />Health</a></div>
<div class="head"><h1>Duplicates</h1>{#if !people}<button class="help6" aria-label="Help with duplicates" title="Help with duplicates" onclick={() => startHelp('duplicates')}>?</button>{/if}</div>
<div class="seg dp-of" role="group" aria-label="Duplicates of what"><button aria-pressed={!people} class:on={!people} onclick={() => { if (people) location.hash = '#/health/duplicates/same' }}>Videos</button><button aria-pressed={people} class:on={people} onclick={() => { if (!demo.duplicates) location.hash = '#/health/duplicates/performers' }}>Performers{#if pairs !== null}<small>{num(pairs)}</small>{/if}</button></div>
{#if people}<DoublePeople bind:total={pairs} />{:else}
<p class="mock dp-lead">Videos you have more than once, and which one to keep. You can make one scene of them. {trash?.on ? 'No video is deleted before you empty the trash.' : 'Your video files are never changed or deleted.'}</p>
{#if got?.groups.length && !plain}<Help of="duplicates" title="You have some videos more than once" says="Want a quick look at how to sort them out?" />{/if}
<div class="dp-pick">
  <div class="seg" role="group" aria-label="Which duplicates">{#each pages as [k, name] (k)}<button aria-pressed={kind === k} class:on={kind === k} onclick={() => turn(k)}>{name}{#if count(k) !== undefined}<small>{num(count(k)!)}</small>{/if}</button>{/each}</div>
  {#if kind === 'alike' || kind === 'other_length'}<div class="seg dp-how" role="group" aria-label="How alike">{#each HOW as [h, name] (h)}<button aria-pressed={how === h} class:on={how === h} onclick={() => (how = h)}>{name}</button>{/each}</div>{/if}
</div>
<p class="mock dp-about">{about[2]}{#if how !== 'all' && (kind === 'alike' || kind === 'other_length')}{' '}{how === 'strict' && kind === 'alike' ? 'Only the same pictures at the same length.' : HOW.find(h => h[0] === how)![2]}{/if}{#if (kind === 'alike' || kind === 'other_length') && got?.unknown}{' '}{num(got.unknown)} {got.unknown === 1 ? 'file has' : 'files have'} no usable fingerprint of {got.unknown === 1 ? 'its' : 'their'} pictures, so {got.unknown === 1 ? 'it' : 'they'} can’t be compared this way.{/if}</p>
{#if done}<div class="strip dp-said" role="status"><span>{done.said}</span>{#if done.binned && kind !== 'trash'}<button class="do see1" onclick={() => turn('trash')}>See the trash</button>{/if}{#if done.undo}<button class="do" disabled={busy} onclick={() => { if (demo.duplicates) return; const undo = done!.undo!; act(async () => { await undo(); return null }) }}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (did = null)}><Icon name="x" /></button></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if problems.length}<div class="wrong" role="alert">{#each problems.slice(0, 5) as p}<p>{p}</p>{/each}{#if problems.length > 5}<p>And {num(problems.length - 5)} more.</p>{/if}</div>{/if}
{#if got && !busy && !wrong && !count(kind)}<p class="dp-none" role="status"><Icon name="check" />{about[3]}</p>{/if}
{#each got?.groups ?? [] as g, i (g.scenes[0].files[0].id + '-' + i)}{@const files = g.scenes.reduce((n, s) => n + s.files.length, 0)}
  <section class="dp-group" aria-label="{num(files)} files, {g.scenes[0].scene.title}">
    <div class="dp-top"><h2>{num(files)} files {#if kind !== 'same'}<span class="dp-sure {sure(g)}">{HOW.find(h => h[0] === sure(g))![1]}</span>{/if}<small>{g.keep ? `Keeping one would free ${bytes(g.extra)}` : `${bytes(g.extra)} more than the largest alone`}</small></h2><button class="do" disabled={busy} onclick={() => leave(all(g), true)}>{kind === 'same' ? 'Keep them all' : 'Not duplicates'}</button></div>
    <div class="dp-list">{#each g.scenes as { scene: s, files: l } (s.id)}<article>
      <a class="dp-pic" href="#/scene/{s.id}" aria-label={s.title}>{#if s.cover}<img class:blur={device.sfw} src={picture(s.cover, 480)} alt="" loading="lazy" />{:else}<Icon name="film" />{/if}</a>
      <div><a class="dp-title" href="#/scene/{s.id}">{s.title}</a><small>{[s.studio?.name, day(s.date), s.performers.length ? together(s.performers.map(p => p.name)) : ''].filter(Boolean).join(' · ')}</small></div>
      {#each l as f (f.id)}<div class="dp-file" class:keep={f.id === g.keep}>{#if f.id === g.keep}<p class="dp-keep"><Icon name="check" /><span><b>Keep this one</b>{#if g.why.length}<small>It is {together(g.why.map(w => WHY[w]))}.</small>{/if}</span></p>{/if}<p>{#each facts(f) as x (x)}<b>{x}</b>{/each}</p>{#if compared(g, f).length}<small class="dp-how-far">{compared(g, f).join(' · ')}{g.keep ? '' : ', next to the longest'}</small>{/if}<small class="dp-path">{f.library}{f.folder ? ` / ${f.folder.replaceAll('/', ' / ')}` : ''} / {f.name}</small>{#if l.length > 1}<small>{f.plays ? 'This is the one that plays' : 'Another file of this scene'}</small>{/if}</div>{/each}
    </article>{/each}</div>
    {#if g.into}<p class="dp-one"><button class="do" disabled={busy} onclick={() => merge(g)}>Make one scene</button><small>“{stays(g)}” stays. It gets the tags, performers, moments, plays and files of the {g.scenes.length > 2 ? 'others' : 'other'}, and plays the one to keep.</small></p>
    {:else if g.scenes.length === 1 && g.keep}{@const go = spares(g)}<p class="dp-one">{#if go.length}
      {#if trash?.on}<button class="do" disabled={busy} onclick={() => send('/trash', go.map(x => x.file.id), 'moved to the trash', '/trash/restore')}>Move {others(g, go.length)} to the trash</button>{:else}<button class="do" onclick={() => turn('extra')}>See what can go</button>{/if}<small>This is one scene now. {go.length === 1 ? 'The other file takes' : 'What it has too many takes'} up {bytes(go.reduce((n, x) => n + x.file.size, 0))}.</small>
    {:else}<small>This is one scene already. Its files differ, so none is suggested to go.</small>{/if}</p>{/if}
  </section>{/each}
{#if kind === 'extra' && extra?.files.length}
  <section class="dp-group" aria-label="Files that can go">
    <div class="dp-top"><h2>{num(extra.files.length)} {extra.files.length === 1 ? 'file' : 'files'} <small>Deleting {extra.files.length === 1 ? 'it' : 'them'} would free {bytes(extra.size)}</small></h2><span class="dp-acts">{#if list}<a class="do" href={list} download="can-go.txt">Save the list</a>{/if}{#if trash?.on}<button class="do" disabled={busy} onclick={() => send('/trash', extra!.files.slice(0, 1000).map(x => x.file.id), 'moved to the trash', '/trash/restore')}>Move {extra.files.length === 1 ? 'it' : extra.files.length > 1000 ? 'the first 1,000' : 'all'} to the trash</button>{/if}</span></div>
    {#if trash && !trash.on}<p class="mock">Alcova can move them to a trash folder for you. Turn it on under <a href="#/settings/libraries">Settings, Folders and files</a>.</p>{/if}
    <ul class="dp-can">{#each extra.files as x (x.file.id)}<li><a class="dp-title" href="#/scene/{x.scene}">{x.title}</a><p>{#each facts(x.file) as t (t)}<b>{t}</b>{/each}</p><small class="dp-path">{x.path ?? place(x.file)}</small><small class="dp-path">Keep {x.keep}</small>{#if trash?.on}<button class="do" disabled={busy} aria-label="Move {x.file.name} to the trash" onclick={() => send('/trash', [x.file.id], 'moved to the trash', '/trash/restore')}>Move to the trash</button>{/if}</li>{/each}</ul>
  </section>{/if}
{#if kind === 'trash' && trash?.files.length}
  <section class="dp-group" aria-label="Files in the trash">
    <div class="dp-top"><h2>{num(trash.files.length)} {trash.files.length === 1 ? 'file' : 'files'}<small>Emptying the trash frees {bytes(trash.size)}</small></h2>
      <span class="dp-acts">{#if emptying}<button class="do" disabled={busy} onclick={() => ask(false)}>Cancel</button><button class="do danger" disabled={busy} onclick={() => send('/trash/empty', trash!.files.slice(0, 1000).map(x => x.id), 'deleted for good')}>Delete {say(Math.min(1000, trash.files.length), 'for good')}</button>{:else}<button class="do" disabled={busy} onclick={() => ask(true)}>Empty the trash…</button>{/if}</span></div>
    {#if emptying}<p class="mock" role="status">They are deleted from the disk. This can’t be undone.{#if alone}{' '}<b>{num(alone)} {alone === 1 ? 'scene has' : 'scenes have'} no other file.</b> {alone === 1 ? 'It keeps its' : 'They keep their'} details, without a video.{/if}</p>{/if}
    <ul class="dp-can">{#each trash.files as x (x.id)}<li>{#if x.title}<a class="dp-title" href="#/scene/{x.scene}">{x.title}</a>{/if}<p><b>{bytes(x.size)}</b><b>moved {ago(x.at)}</b>{#if x.reason}<b>{REASONS[x.reason][0]}</b>{/if}</p><small class="dp-path">{x.path}</small><button class="do" disabled={busy} aria-label="Put {x.name} back" onclick={() => send('/trash/restore', [x.id], 'put back')}>Put back</button></li>{/each}</ul>
  </section>{/if}
{#if got?.groups.length && kind !== 'extra' && kind !== 'trash' && got.groups.length < got[kind]}<button class="every" disabled={busy} onclick={() => read(true)}>Show more</button>{/if}
{#if got?.left}<p class="mock dp-left">{num(got.left)} {got.left === 1 ? 'pair is' : 'pairs are'} left alone. <button class="lnk" disabled={busy} onclick={() => leave(null, false)}>Bring {got.left === 1 ? 'it' : 'them'} back</button></p>{/if}
{/if}
<style>
  .dp-of { max-width: 340px; margin-bottom: 16px; }
  .dp-of small { margin-left: 6px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .dp-of .on small { color: inherit; }
  .dp-group .do { background: var(--bg2); }
  .dp-one { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin-top: 14px; }
  .dp-one small { flex: 1 1 240px; color: var(--dim); }
  /* What was done far down the list is said where one is. A panel with the focus in it is lifted by making it relative, which would move this one away from the finger. */
  .dp-said { position: sticky !important; top: 72px; z-index: 4; background: var(--bg2); box-shadow: 0 0 0 1px var(--line), 0 8px 24px #0006; }
  .dp-can { display: grid; gap: 14px; margin: 0; padding: 0; list-style: none; }
  .dp-can li { display: grid; gap: 3px; min-width: 0; }
  .dp-can p { display: flex; flex-wrap: wrap; gap: 2px 10px; font-variant-numeric: tabular-nums; }
  .dp-can b { font-weight: 550; }
  .dp-can small { color: var(--dim); }
  .dp-acts { display: flex; flex-wrap: wrap; gap: 8px; }
  .dp-can .do { justify-self: start; margin-top: 4px; }
  .dp-group .mock a { color: inherit; text-decoration: underline; }
  .dp-top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 8px 16px; margin-bottom: 12px; }
  .dp-sure { margin-left: 6px; padding: 2px 8px; border-radius: calc(7px * var(--rs)); background: var(--bg2); color: var(--ink); font-size: 13px; font-weight: 600; }
  .dp-sure.loose { background: none; box-shadow: inset 0 0 0 1px var(--dim); color: var(--dim); }
  article .dp-how-far { color: var(--ink); }
  .dp-left { margin-top: 18px; }
  .dp-file.keep { padding: 10px 12px; border-radius: calc(12px * var(--rs)); background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .dp-file .dp-keep { flex-wrap: nowrap; gap: 8px; }
  .dp-keep :global(svg) { flex: none; width: 18px; height: 18px; margin-top: 1px; color: var(--accent); }
  .dp-lead { max-width: 640px; margin: -4px 0 16px; }
  .dp-pick { display: flex; flex-wrap: wrap; gap: 10px 16px; margin-bottom: 14px; }
  .dp-pick .seg { flex: 0 1 560px; }
  .dp-pick .dp-how { flex: 0 1 340px; }
  .dp-pick small { margin-left: 6px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .dp-pick .on small { color: inherit; }
  .dp-about { max-width: 640px; margin: 0 0 18px; }
  .dp-none { display: flex; gap: 10px; align-items: center; color: var(--dim); }
  .dp-none :global(svg) { width: 18px; height: 18px; color: #8fdfb0; }
  .dp-group { margin-bottom: 14px; padding: 14px 16px 16px; border-radius: calc(16px * var(--rs)); background: var(--up); }
  .dp-group h2 { font-size: 16px; }
  .dp-group h2 small { margin-left: 8px; color: var(--dim); font-weight: 450; }
  .dp-list { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 16px; }
  article { display: grid; align-content: start; gap: 8px; min-width: 0; }
  article small { display: block; color: var(--dim); }
  .dp-pic { display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; border-radius: calc(12px * var(--rs)); background: var(--bg2); }
  .dp-pic img { width: 100%; height: 100%; object-fit: cover; }
  .dp-pic img.blur { filter: blur(24px); }
  .dp-title { font-weight: 600; overflow-wrap: anywhere; }
  .dp-file { display: grid; gap: 4px; }
  .dp-file p { display: flex; flex-wrap: wrap; gap: 2px 10px; font-variant-numeric: tabular-nums; }
  .dp-file b { font-weight: 550; }
  .dp-path { overflow-wrap: anywhere; }
  @media (max-width: 560px) { .dp-pick .seg:not(.dp-how) { display: grid; grid-template-columns: 1fr 1fr; flex: 1 1 100%; } }
  @media (max-width: 760px) { .dp-list { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; } .dp-group { padding: 12px; } }
</style>
