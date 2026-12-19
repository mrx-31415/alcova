<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { byId, store } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  /** Changing one tag: its names, description, category and place in the tree. */
  let { t, close, done }: { t: Schemas['Tag']; close: () => void; done: (run: number | null, gone?: number) => void } = $props()
  const m = byId()
  // svelte-ignore state_referenced_locally
  let v = $state({ name: t.name, aliases: [...t.aliases], details: t.details ?? '', category: t.category ?? '', parents: [...t.parents], children: [...t.children] })
  let alias = $state(''), wrong = $state(''), bad = $state(''), busy = $state(false), merging = $state(false), box = $state<HTMLDialogElement>()
  $effect(() => { box?.showModal() })
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
  async function save() {
    busy = true; wrong = ''; bad = ''
    const b: Record<string, unknown> = {}
    if (v.name.trim() !== t.name) b.name = v.name.trim()
    if (!same(v.aliases, t.aliases)) b.aliases = v.aliases
    if (v.details.trim() !== (t.details ?? '')) b.details = v.details.trim() || null
    if (v.category.trim() !== (t.category ?? '')) b.category = v.category.trim() || null
    if (!same([...v.parents].sort(), [...t.parents].sort())) b.parents = v.parents
    if (!same([...v.children].sort(), [...t.children].sort())) b.children = v.children
    if (!Object.keys(b).length) { close(); return }
    try { const r = await api.change<Schemas['TagsChanged']>('/tags/' + t.id, b); store.all = r.tags; done(r.run ?? null) }
    catch (e) { wrong = (e as Error).message; bad = (e as { field?: string }).field ?? '' } finally { busy = false }
  }
  async function mergeInto(into: number) {
    busy = true; wrong = ''
    try { const r = await api.post<Schemas['TagsChanged']>('/tags/merge', { into, tags: [t.id] }); store.all = r.tags; done(r.run ?? null, into) } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function remove() {
    busy = true; wrong = ''
    try { const r = await api.remove<Schemas['TagsChanged']>('/tags/' + t.id); store.all = r.tags; done(r.run ?? null, 0) } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  const addAlias = () => { const a = alias.trim(); if (a && !v.aliases.some(x => x.toLowerCase() === a.toLowerCase())) v.aliases.push(a); alias = '' }
</script>
{#snippet list(k: 'parents' | 'children', name: string)}
  <div class="ef" class:wrong1={bad === k}><span class="lab">{name}</span><div><div class="cf">{#each v[k] as id, i (id)}<span class="ec"><span>{m.get(id)?.name ?? id}</span><button type="button" aria-label="Take away {m.get(id)?.name}" onclick={() => v[k].splice(i, 1)}><Icon name="close" /></button></span>{/each}</div>
    <TagPick label={name} not={[t.id, ...v.parents, ...v.children]} pick={id => v[k].push(id)} /></div></div>
{/snippet}
<dialog id="edit" class="pedit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Edit tag">
  <div class="ehead"><h2>Edit tag</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="ef" class:wrong1={bad === 'name'}><label for="t-name">Name</label><div><input id="t-name" type="text" autocomplete="off" bind:value={v.name} /></div></div>
    <div class="ef" class:wrong1={bad === 'aliases'}><label for="t-aka">Other names</label><div><div class="cf">{#each v.aliases as a, i (a)}<span class="ec"><span>{a}</span><button type="button" aria-label="Remove {a}" onclick={() => v.aliases.splice(i, 1)}><Icon name="close" /></button></span>{/each}</div>
      <input id="t-aka" type="text" placeholder="Add" autocomplete="off" bind:value={alias} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); addAlias() } }} onblur={addAlias} /></div></div>
    <div class="ef" class:wrong1={bad === 'category'}><label for="t-cat">Category</label><div><input id="t-cat" type="text" list="t-cats" placeholder="None" autocomplete="off" bind:value={v.category} /><datalist id="t-cats">{#each store.all?.categories ?? [] as c (c.id)}<option value={c.name}></option>{/each}</datalist></div></div>
    {@render list('parents', 'Above it')}
    {@render list('children', 'Below it')}
    <div class="ef"><label for="t-about">About</label><div><textarea id="t-about" rows="3" bind:value={v.details}></textarea></div></div>
    <section class="fa"><h3>Tidy</h3><p class="hint2">Merging moves its scenes, moments and performers to the other tag, and keeps its name as an other name there. Both can be undone.</p>
      {#if merging}<TagPick label="Merge into" not={[t.id]} pick={mergeInto} />{:else}<div class="row2"><button class="do" type="button" onclick={() => (merging = true)}>Merge into another tag</button><button class="do" type="button" disabled={busy} onclick={remove}>Delete</button></div>{/if}</section>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy} onclick={save}>Save</button></div>
</dialog>
