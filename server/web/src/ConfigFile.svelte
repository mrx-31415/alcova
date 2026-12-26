<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { highlight } from './lib/toml'
  /** The settings file: shown in colour, changed here or anywhere else, kept and brought back. */
  let f = $state<Schemas['ConfigFile'] | null>(null), text = $state(''), editing = $state(false), wrong = $state(''), said = $state(''), busy = $state(false)
  let pre = $state<HTMLElement>(), pick = $state<HTMLInputElement>()
  async function read() { try { f = await api.get<Schemas['ConfigFile']>('/config'); if (!editing) text = f.text } catch (e) { wrong = (e as Error).message } }
  $effect(() => { read() })
  // A change made elsewhere shows up, unless it is being edited here.
  $effect(() => { const t = setInterval(() => { if (!document.hidden && !editing) read() }, 3000); return () => clearInterval(t) })
  async function save() {
    busy = true; wrong = ''; said = ''
    try { f = await api.upload<Schemas['ConfigFile']>('/config', new Blob([text], { type: 'text/plain' })); text = f.text; editing = false; said = 'Saved, and in use' } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function load(e: Event) {
    const file = (e.currentTarget as HTMLInputElement).files?.[0]
    if (!file) return
    text = await file.text(); editing = true; said = `${file.name} is here to check. Save to use it.`; wrong = ''
    ;(e.currentTarget as HTMLInputElement).value = ''
  }
  const follow = (e: Event) => { const t = e.currentTarget as HTMLElement; if (pre) { pre.scrollTop = t.scrollTop; pre.scrollLeft = t.scrollLeft } }
</script>
<p class="hint2" id="s-config"><span class="sr">Config file. </span>The server’s settings, as a file you can also edit elsewhere and keep a copy of{f ? `: ${f.path}` : ''}. A change in the file is used within a few seconds. Keys for databases are kept apart.</p>
<div class="logbar">
  {#if editing}<button class="do main" disabled={busy} onclick={save}>{busy ? 'Saving…' : 'Save'}</button><button class="do" onclick={() => { editing = false; wrong = ''; said = ''; text = f?.text ?? '' }}>Cancel</button>
  {:else}<button class="do" onclick={() => { editing = true; said = '' }}>Edit</button>{/if}
  <a class="do" href="/api/v1/config/file" download="config.toml">Download</a>
  <button class="do" onclick={() => pick?.click()}>Upload</button><input type="file" accept=".toml,text/plain" hidden bind:this={pick} onchange={load} aria-label="Upload a config file" />
</div>
{#if f?.problem}<p class="wrong" role="alert">The file has a mistake, so the settings from before are in use: {f.problem}</p>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if f?.restart && !editing}<p class="mock">The address or server names in it are used the next time Alcova starts.</p>{/if}
{#if said}<p class="mock" role="status">{said}</p>{/if}
<div class="toml" class:editing>
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- only the file, with every character escaped -->
  <pre bind:this={pre} aria-hidden={editing}>{@html highlight(text) + '\n'}</pre>
  {#if editing}<textarea bind:value={text} spellcheck="false" autocomplete="off" aria-label="Config file" onscroll={follow}></textarea>{/if}
</div>
