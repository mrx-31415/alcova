<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { time } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** What a tag looks like, in pictures: ones that show it, and ones that are easily taken for it. */
  let { tag, name }: { tag: number; name: string } = $props()
  type Example = Schemas['TagExample']
  let all = $state<Example[] | null>(null), most = $state(0), wrong = $state(''), busy = $state(false), gone = $state<number | null>(null), open = $state<Example | null>(null), box = $state<HTMLDialogElement>(), note = $state('')
  const can = $derived(!!app.me?.can_edit)
  const groups = $derived(([[true, 'Shows it'], [false, 'Only looks like it']] as const).map(([k, t]) => ({ k, t, of: (all ?? []).filter(e => e.shows === k) })).filter(g => g.of.length))
  const take = (r: Schemas['TagExamples']) => { all = r.examples; most = r.most }
  $effect(() => { const me = tag; untrack(() => { all = null; gone = null; open = null; wrong = '' }); api.get<Schemas['TagExamples']>(`/tags/${me}/examples`).then(r => { if (me === tag) take(r) }).catch(e => { if (me === tag) wrong = (e as Error).message }) })
  $effect(() => { if (open && box && !box.open) box.showModal() })
  async function act(f: () => Promise<Schemas['TagExamples']>) { busy = true; wrong = ''; try { take(await f()); return true } catch (e) { wrong = (e as Error).message; return false } finally { busy = false } }
  const look = (e: Example) => { note = e.note ?? ''; wrong = ''; open = e }
  const shut = async () => { const e = open; if (e && can && note.trim() !== (e.note ?? '') && !(await act(() => api.change(`/tag-examples/${e.id}`, { note })))) return; open = null }
  async function turn() { const e = open!; if (await act(() => api.change(`/tag-examples/${e.id}`, { shows: !e.shows, note }))) open = null }
  async function remove() { const e = open!; if (await act(() => api.remove(`/tag-examples/${e.id}`))) { gone = e.id; open = null } }
  const back = async () => { const id = gone; if (id != null && await act(() => api.change(`/tag-examples/${id}`, { gone: false }))) gone = null }
  async function give(e: Event) { const i = e.currentTarget as HTMLInputElement, files = [...(i.files ?? [])]; i.value = ''; for (const f of files) if (!(await act(() => api.upload(`/tags/${tag}/examples`, f)))) return }
</script>
{#if all && (all.length || can)}
  <section class="exs" aria-label="Examples">
    <div class="head"><h2>Examples</h2>{#if all.length}<span class="n">{all.length}</span>{/if}{#if can && all.length < most}<label class="do">Add a picture<input type="file" accept="image/*" multiple hidden disabled={busy} onchange={give} /></label>{/if}</div>
    {#if !all.length}<p class="hint2">Pictures that show what {name} means, for you and for plugins that learn tags. Take one from a scene with “Example of a tag”, under Moments, or add your own.</p>{/if}
    {#each groups as g (g.k)}<h3 class:not={!g.k}>{g.t}</h3><div class="exgrid">{#each g.of as e (e.id)}<button class="exone" aria-label="{g.t}{e.note ? ': ' + e.note : ''}{e.seconds == null ? '' : `, from a scene at ${time(e.seconds)}`}" onclick={() => look(e)}><span class="pic"><Picture hash={e.picture} sizes="(max-width:760px) 45vw, 220px" /></span>{#if e.note}<small>{e.note}</small>{/if}</button>{/each}</div>{/each}
    {#if wrong && !open}<p class="wrong" role="alert">{wrong}</p>{/if}
    {#if gone != null}<div class="strip" role="status"><span>Example removed</span><button class="do" disabled={busy} onclick={back}>Undo</button><button class="ex" aria-label="Close" onclick={() => (gone = null)}><Icon name="close" /></button></div>{/if}
  </section>
{:else if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if open}
  <dialog class="exlook" bind:this={box} aria-label="Example" oncancel={e => { e.preventDefault(); shut() }}>
    <div class="ltop"><b>{open.shows ? `Shows ${name}` : `Only looks like ${name}`}</b><button class="ex" aria-label="Close" onclick={shut}><Icon name="close" /></button></div>
    <span class="pic"><Picture hash={open.picture} sizes="(max-width:760px) 94vw, 900px" /></span>
    {#if can}<input type="text" maxlength="200" aria-label="Note" placeholder="What to look at, if it isn’t clear" autocomplete="off" bind:value={note} />{:else if open.note}<p>{open.note}</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    <div class="lfoot">{#if open.scene != null}<a class="do" href="#/scene/{open.scene}/{Math.floor(open.seconds ?? 0)}">Go to the scene</a>{/if}{#if can}<button class="do" disabled={busy} onclick={turn}>{open.shows ? 'It only looks like it' : 'It does show it'}</button><button class="do" disabled={busy} onclick={remove}>Remove</button>{/if}</div>
  </dialog>
{/if}
<style>
  .exs { margin: 4px 0 22px; } h3 { margin: 12px 0 8px; font-size: 15px; font-weight: 640; } .not { color: var(--dim); }
  .head .do { display: inline-flex; align-items: center; margin-left: auto; cursor: pointer; }
  .exgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(46%, 180px), 1fr)); gap: 12px 10px; }
  .exone { display: grid; gap: 5px; align-content: start; min-width: 0; text-align: left; } .exone .pic { display: block; aspect-ratio: 16 / 9; border-radius: calc(12px * var(--rs)); overflow: hidden; background: var(--up); }
  .exone .pic :global(img) { width: 100%; height: 100%; object-fit: cover; } .exone small { overflow: hidden; color: var(--dim); text-overflow: ellipsis; white-space: nowrap; }
  .exlook { width: min(900px, 96vw); max-height: 94dvh; padding: 12px 16px 16px; border: 0; border-radius: calc(18px * var(--rs)); background: var(--bg2); color: var(--ink); overflow-y: auto; } .exlook::backdrop { background: #000a; }
  .exlook .pic { display: block; border-radius: calc(12px * var(--rs)); overflow: hidden; background: #000; } .exlook .pic :global(img) { display: block; width: 100%; max-height: 62dvh; object-fit: contain; }
  .ltop { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; } .ltop b { flex: 1; } .exlook > p { margin-top: 10px; }
  .exlook input { width: 100%; height: 46px; margin-top: 10px; padding: 0 14px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .lfoot { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; } .lfoot .do { display: inline-flex; align-items: center; justify-content: center; min-height: 44px; }
</style>
