<script lang="ts">
  import { untrack } from 'svelte'
  import { word } from './lib/answering'
  /** Adds something to a list of a plugin. Open from the start when there is nothing to choose yet. */
  let { title, open, add }: { title: string; open: boolean; add: (request: string, name: string) => Promise<void> } = $props()
  let shown = $state(untrack(() => open)), name = $state(''), busy = $state(false), wrong = $state(''), sent = { name: '', request: '' }
  async function save(e: SubmitEvent) {
    e.preventDefault()
    const n = name.trim()
    if (!n || busy) return
    // The same one again, after no answer came, is not a second one.
    if (sent.name !== n) sent = { name: n, request: word() }
    busy = true; wrong = ''
    try { await add(sent.request, n); shown = false; name = ''; sent = { name: '', request: '' } } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>

{#if shown}
  <form onsubmit={save} aria-label="Add to {title}"><label><span>New name</span><input bind:value={name} maxlength="60" autocomplete="off" /></label>
    <button class="do main" disabled={busy || !name.trim()}>Add</button>{#if !open}<button class="do" type="button" onclick={() => { shown = false; wrong = '' }}>Cancel</button>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}</form>
{:else}<button class="do" aria-label="Add to {title}" onclick={() => (shown = true)}>New…</button>{/if}

<style>
  form { display: flex; flex: 1 1 300px; flex-wrap: wrap; align-items: end; gap: 8px; max-width: 480px; } label { display: grid; flex: 1 1 160px; gap: 6px; font-weight: 600; font-size: 15px; } .wrong { flex-basis: 100%; margin: 0; }
  input { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; } button { min-height: 44px; }
</style>
