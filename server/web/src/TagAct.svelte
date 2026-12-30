<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { byId, store } from './lib/tags.svelte'
  import { demo } from './lib/demo.svelte'
  import { tried } from './lib/tour.svelte'
  import { show } from './lib/way'
  import { untrack } from 'svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  /** One thing done to several tags: merging them, putting them under another, giving them a category, or deleting them. */
  let { what, ids, done, close, to, keep }: { what: 'merge' | 'move' | 'category' | 'delete'; ids: number[]; done: (run: number | null, said: string) => void; close: () => void; to?: Schemas['TheirTag'] | null; /** Which one stays, if that was chosen already */ keep?: number } = $props()
  const help = untrack(() => !!demo.tidy), m = untrack(() => (demo.tidy ? new Map(demo.tidy.tags.map(t => [t.id, t])) : byId())), tags = $derived(ids.map(i => m.get(i)).filter(t => !!t))
  let keepId = $state(untrack(() => keep ?? 0)), under = $state<number | null>(null), cat = $state(''), wrong = $state(''), busy = $state(false), box = $state<HTMLDialogElement>()
  $effect(() => { if (box) show(box, help) })
  $effect(() => { if (!keepId && tags.length) keepId = [...tags].sort((a, b) => b.scenes - a.scenes)[0].id })
  const title = $derived({ merge: `Merge ${num(ids.length)} tags`, move: `Put ${num(ids.length)} ${ids.length === 1 ? 'tag' : 'tags'} under another`, category: `Category of ${num(ids.length)} ${ids.length === 1 ? 'tag' : 'tags'}`, delete: `Delete ${num(ids.length)} ${ids.length === 1 ? 'tag' : 'tags'}` }[what])
  async function go() {
    if (help) return tried()
    busy = true; wrong = ''
    try {
      let r: Schemas['TagsChanged']
      if (what === 'merge') r = await api.post('/tags/merge', { into: keepId, tags: ids.filter(i => i !== keepId), ...(to ? { link: { endpoint: to.endpoint, id: to.id } } : {}) })
      else if (what === 'move') r = await api.post('/tags/change', { tags: ids, parent: under })
      else if (what === 'category') r = await api.post('/tags/change', { tags: ids, category: cat.trim() || null })
      else { let last: Schemas['TagsChanged'] | null = null; for (const i of ids) last = await api.remove<Schemas['TagsChanged']>('/tags/' + i); r = last! }
      store.all = r.tags
      const name = (i: number | null) => (i ? m.get(i)?.name ?? '' : '')
      done(r.run ?? null, { merge: `Merged into ${name(keepId)}`, move: `Put under ${name(under)}`, category: cat.trim() ? `Category ${cat.trim()}` : 'Category taken away', delete: `Deleted ${num(ids.length)} ${ids.length === 1 ? 'tag' : 'tags'}` }[what])
    } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  const ready = $derived(what === 'merge' ? ids.length > 1 : what === 'move' ? under != null : true)
</script>
<dialog id="edit" class="tact" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={title}>
  <div class="ehead"><h2>{title}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if what === 'merge'}<p class="hint2">Scenes, moments and performers of the others go to the one you keep, and their names become its other names.{#if to} The one you keep is linked to {#if to.page}<a class="ext1" href={to.page} target="_blank" rel="noreferrer">{to.name}</a>{:else}{to.name}{/if} on {to.service}, and takes that name.{/if} It can be undone.</p>
      <div class="keep1" role="radiogroup" aria-label="Keep">{#each tags as t (t.id)}<label class="tick"><input type="radio" name="keep" checked={keepId === t.id} onchange={() => (keepId = t.id)} /><span><b>{t.name}</b><small>{num(t.scenes)} scenes{t.category ? ` · ${t.category}` : ''}</small></span></label>{/each}</div>
    {:else if what === 'move'}<p class="hint2">They stay where they are as well. Take a tag from under one on its own page.</p>
      {#if under != null}<p class="chosen1"><span class="chip1">{m.get(under)?.name}</span><button class="lnk" type="button" onclick={() => (under = null)}>Another</button></p>{:else}<TagPick label="Put under" pick={i => (under = i)} not={ids} />{/if}
    {:else if what === 'category'}<input type="text" aria-label="Category" placeholder="A category, or empty for none" list="cats1" bind:value={cat} autocomplete="off" /><datalist id="cats1">{#each store.all?.categories ?? [] as c (c.id)}<option value={c.name}></option>{/each}</datalist><p class="hint2">A new name makes a category of your own.</p>
    {:else}<p>{tags.map(t => t.name).join(', ')}</p><p class="hint2">Scenes, moments and performers lose {ids.length === 1 ? 'it' : 'them'}: {num(tags.reduce((n, t) => n + t.scenes, 0))} scenes. Tags below stay. It can be undone.</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || !ready} onclick={go}>{{ merge: 'Merge', move: 'Put under', category: 'Save', delete: 'Delete' }[what]}</button></div>
</dialog>
