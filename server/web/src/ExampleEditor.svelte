<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { clock } from './lib/format'
  import { byId, load, store } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  /** Keeps the picture at a time in a scene as an example of a tag: what it means, or what is easily taken for it. */
  let { scene, at, length = null, tags = [], close, done }: { scene: number; at: number; length?: number | null; /** Of the scene, to choose from first */ tags?: { id: number; name: string }[]; close: () => void; done: (tag: { id: number; name: string }) => void } = $props()
  const fit = (t: number) => Math.round(Math.min(Math.max(0, t), length ? Math.max(0, length - 0.1) : Infinity) * 10) / 10
  let seconds = $state(untrack(() => fit(at))), tag = $state<{ id: number; name: string } | null>(null), shows = $state(true), note = $state(''), wrong = $state(''), busy = $state(false), box = $state<HTMLDialogElement>()
  // The picture there is stays until the next one is here.
  let shown = $state(''), failed = $state(false)
  const want = $derived(`/api/v1/scenes/${scene}/frame?at=${seconds}&exact=true&large=true`)
  $effect(() => {
    const url = want, wait = setTimeout(() => { const i = new Image(); i.onload = () => { if (url === want) { shown = url; failed = false } }; i.onerror = () => { if (url === want) failed = true }; i.src = url }, untrack(() => shown) ? 150 : 0)
    return () => clearTimeout(wait)
  })
  $effect(() => { box?.showModal(); untrack(() => load().catch(e => (wrong = `The tags can’t be shown: ${(e as Error).message}`))) })
  const choose = (id: number) => { const t = store.all && byId().get(id); if (t) pick({ id, name: t.name }) }
  const pick = (t: { id: number; name: string }) => { tag = t; wrong = '' }
  async function save() {
    if (!tag) { wrong = 'Choose a tag first'; return }
    busy = true; wrong = ''
    try { await api.post(`/tags/${tag.id}/examples`, { scene, seconds, shows, note: note.trim() || null }); done(tag) } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>
<dialog id="edit" class="exed" bind:this={box} onkeydown={e => e.stopPropagation()} oncancel={e => { e.preventDefault(); if (!busy) close() }} aria-label="Add an example">
  <div class="ehead"><h2>Example of a tag</h2><button class="ex" aria-label="Close" disabled={busy} onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="pic shot1" class:wait={shown !== want && !failed}>{#if failed}<p>There is no picture here</p>{:else if shown}<img src={shown} alt="The scene at {clock(seconds)}" />{/if}</div>
    <div class="steps" role="group" aria-label="Time">{#each [[-1, '−1 s'], [-0.1, '−0.1']] as const as [d, t] (d)}<button class="do" type="button" aria-label="{d === -1 ? '1 second' : '0.1 seconds'} back" onclick={() => (seconds = fit(seconds + d))}>{t}</button>{/each}<output>{clock(seconds)}</output>{#each [[0.1, '+0.1'], [1, '+1 s']] as const as [d, t] (d)}<button class="do" type="button" aria-label="{d === 1 ? '1 second' : '0.1 seconds'} on" onclick={() => (seconds = fit(seconds + d))}>{t}</button>{/each}</div>
    <div class="ef"><span class="lab">Tag</span><div>
      {#if tag}<div class="cf"><span class="ec"><span>{tag.name}</span><button type="button" aria-label="Choose another tag than {tag.name}" onclick={() => (tag = null)}><Icon name="close" /></button></span></div>
      {:else}{#if tags.length}<div class="cf from">{#each tags as t (t.id)}<button class="ft" type="button" onclick={() => pick(t)}>{t.name}</button>{/each}</div>{/if}<TagPick label="Another tag" pick={choose} />{/if}</div></div>
    <div class="ef"><span class="lab">This picture</span><div class="seg" role="group" aria-label="This picture">{#each [[true, 'Shows it'], [false, 'Only looks like it']] as const as [k, t] (k)}<button type="button" aria-pressed={shows === k} onclick={() => (shows = k)}>{t}</button>{/each}</div></div>
    <div class="ef"><label for="ex-note">Note</label><input id="ex-note" type="text" maxlength="200" placeholder="What to look at, if it isn’t clear" autocomplete="off" bind:value={note} /></div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" disabled={busy} onclick={close}>Cancel</button><button class="do main" disabled={busy || failed} onclick={save}>Save</button></div>
</dialog>
<style>
  .shot1 { position: relative; flex: none; display: grid; place-items: center; width: min(100%, 42dvh * 16 / 9); aspect-ratio: 16 / 9; margin: 0 auto; border-radius: calc(12px * var(--rs)); overflow: hidden; background: #000; color: #fff; }
  .shot1 img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; } .wait img { opacity: .7; }
  .steps { display: flex; align-items: center; justify-content: center; gap: 6px; margin: 10px 0; } .steps output { min-width: 84px; text-align: center; font-weight: 650; font-variant-numeric: tabular-nums; }
  .steps .do { min-width: 58px; padding: 0 8px; }
  .from { margin-bottom: 8px; max-height: 132px; overflow-y: auto; }
</style>
