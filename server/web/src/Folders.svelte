<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Looking around in the folders of the server's computer, as a phone can't. */
  let { choose, cancel, say, files = false }: { /** Pick a database file instead of a folder */ files?: boolean; choose: (path: string) => Promise<void>; cancel: () => void; /** Instead of what it says about a folder with videos */ say?: string } = $props()
  let here = $state<Schemas['Inside'] | null>(null), path = $state(''), wrong = $state(''), busy = $state(false)
  let opening = $state<string | null>(null)
  const current = $derived(here?.path === path && opening === null)
  let turn = 0
  async function go(p: string) {
    const me = ++turn, before = path
    opening = p; wrong = ''
    try {
      const r = await api.get<Schemas['Inside']>('/server/folders?path=' + encodeURIComponent(p))
      if (me !== turn) return
      // A slow answer never replaces what was typed meanwhile.
      if (path === before) path = r.path
      here = r; wrong = ''
    } catch (e) { if (me === turn) wrong = (e as Error).message }
    finally { if (me === turn) opening = null }
  }
  async function use(at = path) { busy = true; wrong = ''; try { await choose(at) } catch (e) { wrong = (e as Error).message } busy = false }
  const last = (p: string) => p.split(/[\\/]/).filter(Boolean).at(-1) ?? p
  go('')
</script>
<div class="folders">
  <form onsubmit={e => { e.preventDefault(); if (!current && opening !== path && !busy) go(path) }}>
    <div class="where"><input aria-label="Folder on the server" bind:value={path} disabled={busy} autocapitalize="off" autocomplete="off" spellcheck="false" /></div>
    <div class="buttons">
      {#if current && files}{:else if current}
        <button type="button" class="do main" disabled={busy} onclick={() => use()}>Use this folder</button>
      {:else}
        <button type="submit" class="do main" disabled={opening === path || busy}>{opening === path ? 'Opening…' : 'Open'}</button>
      {/if}
      <button type="button" class="do" disabled={busy} onclick={cancel}>Cancel</button>
    </div>
  </form>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if here}
    <ul>
      {#if here.up}<li><button onclick={() => go(here!.up!)}><Icon name="back" />Back to {here.up}</button></li>{/if}
      {#if files}{#each here.databases as f (f)}<li><button class="file" disabled={busy} onclick={() => { path = here!.path; use(f) }}>{last(f)}<small>Use this file</small></button></li>{/each}{/if}
      {#each here.folders as f (f)}<li><button onclick={() => go(f)}>{last(f)}</button></li>{:else}<li class="none">No folders in here</li>{/each}
    </ul>
    <p class="say">{#if say}{say}{:else}{here.videos ? `${num(here.videos)} ${here.videos === 1 ? 'video' : 'videos'} directly in here. ` : ''}Folders inside it are included. Files are only read, never changed.{/if}</p>
  {/if}
</div>
