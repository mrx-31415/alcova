<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { television } from './lib/arrows'
  import { byId, load, store } from './lib/tags.svelte'
  import { demo } from './lib/demo.svelte'
  import { tried } from './lib/tour.svelte'
  import { show } from './lib/way'
  import Icon from './Icon.svelte'
  import MomentTimes from './MomentTimes.svelte'
  import TagPick from './TagPick.svelte'
  /** Adds or changes a moment. The scene plays in here, from the start to the end, so what is marked can be seen. */
  let { scene, id, at = 0, first = [], length = null, draft, keep, close, done = () => {} }: {
    scene: number; id?: number; at?: number; /** Tags it starts with */ first?: number[]; length?: number | null; close: () => void
    /** One that isn't saved yet, and who takes it when it is right */ draft?: Schemas['MomentEdit']; keep?: (m: Schemas['MomentEdit']) => void
    done?: (saved: Schemas['MomentSaved'] | null, removed?: Schemas['MomentEdit']) => void
  } = $props()
  let start = $state(untrack(() => draft?.seconds ?? Math.max(0, at))), end = $state<number | null>(untrack(() => draft?.end ?? null)), title = $state(untrack(() => draft?.title ?? '')), tags = $state<number[]>(untrack(() => [...(draft?.tags ?? first)]))
  let wrong = $state(''), busy = $state(false), ready = $state(untrack(() => !id)), box = $state<HTMLDialogElement>()
  // A new one needs its tag first. On a touch screen the keyboard would cover the rest, so there it waits for a tap.
  $effect(() => { if (box) { show(box, untrack(() => !!demo.adding)); untrack(() => { if (!id && !draft && !demo.adding && !tags.length && !television() && matchMedia('(hover: hover)').matches) box!.querySelector<HTMLElement>('#mtags')?.focus() }) } })
  $effect(() => { const t = demo.adding?.tag; if (t) untrack(() => { if (!tags.length) tags = [t] }) })
  $effect(() => untrack(() => {
    load().catch(() => {})
    if (id) api.get<Schemas['MomentSaved']>(`/moments/${id}`).then(m => { start = m.saved.seconds; end = m.saved.end ?? null; title = m.saved.title ?? ''; tags = m.saved.tags ?? []; ready = true }).catch(e => (wrong = (e as Error).message))
  }))
  const m = $derived(store.all ? byId() : new Map())
  async function save() {
    const b = { seconds: start, end, title: title.trim() || null, tags }
    if (demo.adding) return tried()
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
<dialog id="edit" class="medit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={keep ? 'Correct it' : id ? 'Edit moment' : 'Add a moment'}>
  <div class="ehead"><h2>{keep ? 'Correct it' : id ? 'Edit moment' : 'Add a moment'}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if ready}
      <div class="ef"><label for="mtags">Tags</label><div>
        <div class="cf">{#each tags as t, i (t)}<span class="ec"><span>{m.get(t)?.name ?? t}</span>{#if i}<button type="button" class="first1" aria-label="Make {m.get(t)?.name} the main tag" onclick={() => (tags = [t, ...tags.filter(x => x !== t)])}>Make main</button>{:else if tags.length > 1}<em>main</em>{/if}<button type="button" aria-label="Remove {m.get(t)?.name}" onclick={() => (tags = tags.filter(x => x !== t))}><Icon name="close" /></button></span>{/each}</div>
        <TagPick id="mtags" label="Add a tag" pick={t => (tags = tags.includes(t) ? tags : [...tags, t])} not={tags} /></div></div>
      <MomentTimes {scene} {length} bind:start bind:end />
      <div class="ef"><label for="mtitle">Title</label><input id="mtitle" type="text" maxlength="200" placeholder="Empty uses its main tag's name" bind:value={title} autocomplete="off" /></div>
    {/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot">{#if id}<button class="do danger" disabled={busy} onclick={remove}>Remove</button>{/if}<button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || !ready} onclick={save}>Save</button></div>
</dialog>
