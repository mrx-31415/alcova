<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { did, leave } from './lib/collections.svelte'
  import Icon from './Icon.svelte'
  /** A collection's name and description, or a new one. */
  let { k = null, close, done = () => {}, plain }: { k?: Schemas['Collection'] | null; close: () => void; done?: () => void; /** Takes the chosen picture away */ plain?: () => void } = $props()
  let name = $state(untrack(() => k?.name ?? '')), details = $state(untrack(() => k?.details ?? '')), wrong = $state(''), busy = $state(false), sure = $state(false), box = $state<HTMLDialogElement>(), field = $state<HTMLInputElement>()
  $effect(() => { box?.showModal(); if (untrack(() => !k)) field?.focus() })
  async function run(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const save = (e: Event) => { e.preventDefault(); run(async () => {
    if (k) { const r = await api.change<Schemas['CollectionChanged']>('/collections/' + k.id, { name, details }); if (r.run) did(r.run, 'Saved'); close(); done() }
    else { const r = await api.post<Schemas['CollectionChanged']>('/collections', { name }); close(); location.hash = '#/collection/' + r.id }
  }) }
  const remove = () => run(async () => { const r = await api.remove<Schemas['CollectionChanged']>('/collections/' + k!.id); close(); leave('#/collections', r.run, `Deleted ${k!.name}`) })
</script>
<dialog id="edit" class="ked" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={k ? 'Edit collection' : 'New collection'}>
  <form onsubmit={save}>
    <div class="ehead"><h2>{k ? 'Edit collection' : 'New collection'}</h2><button class="ex" type="button" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
    <div class="ebody">
      <div class="ef"><label for="k-name">Name</label><div><input id="k-name" type="text" maxlength="200" autocomplete="off" bind:this={field} bind:value={name} /></div></div>
      {#if k}<div class="ef"><label for="k-details">About</label><div><textarea id="k-details" rows="4" bind:value={details}></textarea></div></div>
        {#if k.picture_chosen && plain}<button class="do" type="button" onclick={plain}>Use its first scene’s picture</button>{/if}
        {#if sure}<div class="strip"><span>Delete it? Its scenes stay, and it can be undone.</span><button class="do" type="button" disabled={busy} onclick={remove}>Delete</button></div>
        {:else}<button class="do" type="button" onclick={() => (sure = true)}>Delete collection…</button>{/if}
      {:else}<p class="hint2">Add scenes from a scene’s own page, or choose several under Scenes with Select.</p>{/if}
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    </div>
    <div class="efoot"><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || !name.trim()}>{k ? 'Save' : 'Make it'}</button></div>
  </form>
</dialog>
<style>
  .ked { height: auto; }
  form { display: contents; }
  .strip { margin: 10px 0 0; }
</style>
