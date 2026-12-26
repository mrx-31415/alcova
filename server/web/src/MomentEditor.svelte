<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { clock, place } from './lib/format'
  import { play } from './lib/stream'
  import { byId, load, store } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  /** Adds or changes a moment. The scene plays in here, from the start to the end, so what is marked can be seen. */
  let { scene, id, at = 0, first = [], length = null, draft, keep, close, done = () => {} }: {
    scene: number; id?: number; at?: number; /** Tags it starts with */ first?: number[]; length?: number | null; close: () => void
    /** One that isn't saved yet, and who takes it when it is right */ draft?: Schemas['MomentEdit']; keep?: (m: Schemas['MomentEdit']) => void
    done?: (saved: Schemas['MomentSaved'] | null, removed?: Schemas['MomentEdit']) => void
  } = $props()
  let start = $state(untrack(() => draft?.seconds ?? Math.max(0, at))), end = $state<number | null>(untrack(() => draft?.end ?? null)), title = $state(untrack(() => draft?.title ?? '')), tags = $state<number[]>(untrack(() => [...(draft?.tags ?? first)]))
  let wrong = $state(''), busy = $state(false), ready = $state(untrack(() => !id)), box = $state<HTMLDialogElement>(), v = $state<HTMLVideoElement>()
  let failed = $state('')
  $effect(() => { box?.showModal() })
  $effect(() => untrack(() => {
    load().catch(() => {})
    if (id) api.get<Schemas['MomentSaved']>(`/moments/${id}`).then(m => { start = m.saved.seconds; end = m.saved.end ?? null; title = m.saved.title ?? ''; tags = m.saved.tags ?? []; ready = true; show(start) }).catch(e => (wrong = (e as Error).message))
  }))
  const m = $derived(store.all ? byId() : new Map())
  const most = $derived(length ?? Infinity)
  /** The preview goes to a place, and keeps playing from there. */
  // Jumps while one is still being made wait, and only the last of them is made: tapping several times doesn't queue them up.
  // The video stays still at the new place, which is quicker to show than playing from it.
  let next: number | null = null
  function show(t: number) {
    if (!v || v.readyState === 0) return
    if (!v.paused) v.pause()
    if (v.seeking) { next = t; return }
    v.currentTime = t
  }
  const caught = () => { if (next != null && v) { const t = next; next = null; v.currentTime = t } }
  function preview(el: HTMLVideoElement) {
    el.muted = true
    const stop = play(el, scene, why => (failed = why), () => {})
    el.addEventListener('loadedmetadata', () => { el.currentTime = start; el.play().catch(() => {}) }, { once: true })
    // Round and round between the start and the end, or the first few seconds when there is no end.
    const round = () => { if (el.paused) return; const last = end ?? start + 8; if (el.currentTime > last || el.currentTime < start - 1) el.currentTime = start }
    el.addEventListener('timeupdate', round)
    return { destroy() { el.removeEventListener('timeupdate', round); stop() } }
  }
  const fit = (t: number) => Math.round(Math.min(Math.max(0, t), most) * 10) / 10
  function setStart(t: number) { start = fit(t); if (end != null && end <= start) end = fit(start + 1); show(start) }
  function setEnd(t: number | null) { end = t == null ? null : fit(Math.max(t, start + 0.1)); if (end != null) show(Math.max(start, end - 3)) }
  const STEPS = [-5, -1, -0.1, 0.1, 1, 5]
  async function save() {
    const b = { seconds: start, end, title: title.trim() || null, tags }
    if (keep) return keep(b)
    busy = true; wrong = ''
    try { done(id ? await api.put<Schemas['MomentSaved']>(`/moments/${id}`, b) : await api.post<Schemas['MomentSaved']>('/moments', { ...b, scene })) }
    catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function remove() {
    if (!id) return
    busy = true; wrong = ''
    try { done(null, await api.remove<Schemas['MomentEdit']>(`/moments/${id}`)) } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>
{#snippet when(label: string, t: number, set: (t: number) => void)}
  <div class="tset" role="group" aria-label={label}>
    <input type="text" inputmode="decimal" aria-label="{label}, time" value={clock(t)} onchange={e => { const x = place(e.currentTarget.value); if (x == null) e.currentTarget.value = clock(t); else set(x) }} />
    <button type="button" class="do" title="Where the video is now" onclick={() => v && set(v.currentTime)}>Here</button>
    <div class="steps">{#each STEPS as d (d)}<button type="button" class="do" aria-label="{label} {d > 0 ? 'later' : 'earlier'} by {Math.abs(d)} s" onclick={() => set(t + d)}>{d > 0 ? '+' : '−'}{Math.abs(d)}</button>{/each}</div>
  </div>
{/snippet}
<dialog id="edit" class="medit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={keep ? 'Correct it' : id ? 'Edit moment' : 'Add a moment'}>
  <div class="ehead"><h2>{keep ? 'Correct it' : id ? 'Edit moment' : 'Add a moment'}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="mprev">
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={v} use:preview onseeked={caught} preload="auto" playsinline controls></video>
      {#if failed}<p class="wrong">Couldn't play this: {failed}</p>{/if}
    </div>
    {#if ready}
      <div class="ef"><label for="mstart">Start</label><div id="mstart">{@render when('Start', start, setStart)}</div></div>
      <div class="ef"><label for="mends">End</label><div><label class="tick mends"><input id="mends" type="checkbox" checked={end != null} onchange={e => setEnd(e.currentTarget.checked ? start + 10 : null)} />It ends{#if end != null}, {clock(end - start)} later{/if}</label>
        {#if end != null}{@render when('End', end, setEnd)}{/if}</div></div>
      <div class="ef"><label for="mtitle">Title</label><input id="mtitle" type="text" maxlength="200" placeholder="Empty uses its main tag's name" bind:value={title} autocomplete="off" /></div>
      <div class="ef"><label for="mtags">Tags</label><div>
        <div class="cf">{#each tags as t, i (t)}<span class="ec"><span>{m.get(t)?.name ?? t}</span>{#if i}<button type="button" class="first1" aria-label="Make {m.get(t)?.name} the main tag" onclick={() => (tags = [t, ...tags.filter(x => x !== t)])}>Make main</button>{:else if tags.length > 1}<em>main</em>{/if}<button type="button" aria-label="Remove {m.get(t)?.name}" onclick={() => (tags = tags.filter(x => x !== t))}><Icon name="close" /></button></span>{/each}</div>
        <TagPick label="Add a tag" pick={t => (tags = tags.includes(t) ? tags : [...tags, t])} not={tags} /></div></div>
    {/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot">{#if id}<button class="do danger" disabled={busy} onclick={remove}>Remove</button>{/if}<button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || !ready} onclick={save}>Save</button></div>
</dialog>
