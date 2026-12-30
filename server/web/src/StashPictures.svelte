<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import Folders from './Folders.svelte'
  import Icon from './Icon.svelte'
  /** Where Stash's covers and photos are here: looked for, or picked. Shown from there, nothing needs copying. */
  let { folder = $bindable(null), generated = $bindable(null), own = $bindable(false), busy = $bindable(false), known = null, web = true }:
    { /** Stash's folder, once it is known to be the right one */ folder?: string | null; /** Its folder with previews and timelines */ generated?: string | null; /** Keep copies from the start */ own?: boolean; /** Looking, or picking */ busy?: boolean; /** The folder used until now */ known?: string | null; /** Stash has a web address to fetch them from */ web?: boolean } = $props()
  let got = $state.raw<Schemas['FoundPictures'] | null>(null), wrong = $state(''), picking = $state(false), pointing = $state(false), looking = $state(false)
  $effect(() => { busy = looking || picking || pointing })
  async function look(at?: string) {
    looking = true; wrong = ''
    try {
      const r = await api.post<Schemas['FoundPictures']>('/stash/pictures', at ? { folder: at } : {})
      if (at && !r.folder) throw new Error(r.found ? `Only ${r.found} of ${r.tried} pictures tried are there. It may be an old copy.` : 'Stash’s pictures aren’t in this folder. Choose the one Stash calls its blobs folder.')
      got = r; folder = r.folder ?? null; generated = r.generated ?? null; picking = false
    } catch (e) { if (at) throw e; wrong = (e as Error).message } finally { looking = false }
  }
  async function point(at: string) {
    const r = await api.post<Schemas['FoundPictures']>('/stash/pictures', { folder: folder ?? undefined, generated: at })
    if (!r.generated) throw new Error('Nothing Stash made of your videos is in this folder. Choose the one Stash calls its generated folder.')
    got = { ...got!, ...r }; generated = r.generated; pointing = false
  }
  untrack(() => look(known ?? undefined).catch(() => look()))
</script>
<div class="sets">
  <div class="set1 tall" role="group" aria-label="Covers and photos">
    <div><h3>Covers and photos</h3>
      {#if looking && !got}<p role="status">Looking for the folder Stash keeps them in…</p>
      {:else if got && !got.apart}<p>Stash keeps them in its database, so they come along with it.</p>
      {:else if folder}<p role="status" class="yes"><Icon name="check" /><span>Shown straight from Stash's folder, so nothing has to be copied: <b>{folder}</b></span></p>
      {:else if got}<p role="status">{got.tried ? `Stash keeps them in a folder${got.in_stash ? ` it calls ${got.in_stash}` : ''}, and Alcova didn't find it here.` : 'Stash has none yet.'}{got.tried ? web ? ' You can point to it. Otherwise Alcova gets them from Stash after the copy, while you look around.' : ' Point to it, or they stay behind.' : ''}</p>{/if}
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}</div>
    {#if picking}<Folders say="Choose the folder with Stash's pictures. Stash calls it blobs." choose={at => look(at)} cancel={() => (picking = false)} />
      <p>If Alcova runs in a container, that folder has to be shared with it first. Being able to read it is enough.</p>
    {:else if got?.apart && got.tried}<div class="buttons"><button type="button" class="do" onclick={() => (picking = true)}>{folder ? 'Another folder' : 'Choose the folder'}</button></div>{/if}
  </div>
  {#if got?.apart && !picking && (folder || web)}<div class="set1"><div><h3>Keep copies in Alcova</h3><p>{own ? 'Alcova makes its own copies in the background, after the library is here.' : 'For when Stash or its disk is often off. If you move over for good, they are copied either way.'}</p></div>
    <button class="flip" type="button" role="switch" aria-checked={own} aria-label="Keep copies in Alcova" onclick={() => (own = !own)}><i></i></button></div>{/if}
</div>
{#if got?.scenes_tried}<div class="sets"><div class="set1 tall" role="group" aria-label="Previews and timelines">
  <div><h3>Previews and timelines</h3>
    {#if generated}<p role="status" class="yes"><Icon name="check" /><span>Stash made them already{got.scenes_found < got.scenes_tried ? ` for ${got.scenes_found} of ${got.scenes_tried} videos tried` : ''}. Alcova uses those and only makes what is missing: <b>{generated}</b></span></p>
    {:else}<p role="status">Did Stash make them already? Point to its folder{got.generated_in_stash ? `, which it calls ${got.generated_in_stash}` : ' called generated'}, and Alcova uses those. Otherwise it makes its own, which can take days for a large library.</p>{/if}</div>
  {#if pointing}<Folders say="Choose the folder with what Stash made. Stash calls it generated." choose={point} cancel={() => (pointing = false)} />
  {:else}<div class="buttons"><button type="button" class="do" onclick={() => (pointing = true)}>{generated ? 'Another folder for these' : 'Choose their folder'}</button></div>{/if}
</div></div>{/if}
<style>
  .yes { display: flex; align-items: flex-start; gap: 8px; } .yes :global(svg) { flex: none; width: 20px; height: 20px; margin-top: 1px; color: var(--good); } .yes b { color: var(--ink); font-weight: 600; } p { overflow-wrap: anywhere; }
  .sets { box-shadow: inset 0 0 0 1px var(--line); }
</style>
