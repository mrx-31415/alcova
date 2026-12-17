<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Looking around in the folders of the server's computer, as a phone can't. */
  let { choose, cancel }: { choose: (path: string) => Promise<void>; cancel: () => void } = $props()
  let here = $state<Schemas['Inside'] | null>(null), path = $state(''), wrong = $state(''), busy = $state(false)
  let turn = 0
  async function go(p: string) {
    const me = ++turn, before = path
    try {
      const r = await api.get<Schemas['Inside']>('/server/folders?path=' + encodeURIComponent(p))
      if (me !== turn) return
      // A slow answer never replaces what was typed meanwhile.
      if (path === before) path = r.path
      here = r; wrong = ''
    } catch (e) { if (me === turn) wrong = (e as Error).message }
  }
  async function use() { busy = true; wrong = ''; try { await choose(path) } catch (e) { wrong = (e as Error).message } busy = false }
  const last = (p: string) => p.split(/[\\/]/).filter(Boolean).at(-1) ?? p
  go('')
</script>
<div class="folders">
  <form class="where" onsubmit={e => { e.preventDefault(); go(path) }}><input aria-label="Folder on the server" bind:value={path} autocapitalize="off" autocomplete="off" spellcheck="false" /><button class="do">Open</button></form>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if here}
    <ul>
      {#if here.up}<li><button onclick={() => go(here!.up!)}><Icon name="back" />Back to {here.up}</button></li>{/if}
      {#each here.folders as f (f)}<li><button onclick={() => go(f)}>{last(f)}</button></li>{:else}<li class="none">No folders in here</li>{/each}
    </ul>
    <p class="say">{here.videos ? `${num(here.videos)} ${here.videos === 1 ? 'video' : 'videos'} directly in here. ` : ''}Folders inside it are included. Files are only read, never changed.</p>
  {/if}
  <div class="buttons"><button class="do main" disabled={busy || !here} onclick={use}>Use this folder</button><button class="do" onclick={cancel}>Cancel</button></div>
</div>
