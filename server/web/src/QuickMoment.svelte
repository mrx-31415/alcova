<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { clock } from './lib/format'
  import { guess, load } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  /** A moment in two steps while watching: its tag, and Enter. The time is the one the button was pressed at. */
  let { scene, at, close, done, more }: { scene: number; at: number; close: () => void; done: (m: Schemas['MomentSaved']) => void; /** To the whole editor, with the tag found so far */ more: (tags: number[]) => void } = $props()
  const seconds = untrack(() => Math.round(at * 10) / 10)
  let typed = $state(''), on = $state(0), wrong = $state(''), busy = $state(false), box = $state<HTMLDialogElement>(), field = $state<HTMLInputElement>()
  const hits = $derived(guess(typed, [], 6)), pick = $derived(hits[on] ?? hits[0])
  $effect(() => { box?.showModal(); field?.focus(); untrack(() => load().catch(e => (wrong = (e as Error).message))) })
  async function save() {
    if (busy) return
    if (!pick) { wrong = typed.trim() ? 'No tag has that name' : 'Type a tag first'; field?.focus(); return }
    busy = true; wrong = ''
    try { done(await api.post<Schemas['MomentSaved']>('/moments', { scene, seconds, end: null, title: null, tags: [pick.id] })) }
    catch (e) { wrong = `It isn't saved: ${(e as Error).message}`; busy = false }
  }
  function keys(e: KeyboardEvent) {
    // The page and the player have keys of their own.
    e.stopPropagation()
    if (e.isComposing) return
    if (e.key === 'Escape') { e.preventDefault(); if (!busy) close() }
    else if (e.key === 'Enter' && e.shiftKey) { e.preventDefault(); if (!busy) more(pick ? [pick.id] : []) }
    else if (e.key === 'Enter' && e.target === field) { e.preventDefault(); if (!e.repeat) save() }
    else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && e.target === field && hits.length) { e.preventDefault(); on = (hits.indexOf(pick!) + (e.key === 'ArrowDown' ? 1 : hits.length - 1)) % hits.length }
  }
</script>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog class="quick1" bind:this={box} aria-label="Quick moment" onkeydown={keys} oncancel={e => { e.preventDefault(); if (!busy) close() }}>
  <div class="q1"><h2>Moment at {clock(seconds)}</h2><button class="ex" aria-label="Close" disabled={busy} onclick={close}><Icon name="close" /></button></div>
  <input type="text" bind:this={field} role="combobox" aria-label="Tag" aria-expanded={hits.length > 0} aria-controls="q1hits" aria-activedescendant={pick ? `q1-${pick.id}` : undefined} aria-autocomplete="list" placeholder="Type a tag" autocomplete="off" autocapitalize="off" enterkeyhint="done" value={typed} oninput={e => { typed = e.currentTarget.value; on = 0; wrong = '' }} />
  <div class="hits1" id="q1hits" role="listbox" aria-label="Tags">{#each hits as h, i (h.id)}<button type="button" role="option" id="q1-{h.id}" aria-selected={h === pick} tabindex="-1" onclick={() => { on = i; field?.focus() }}>{h.name}</button>{/each}</div>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  <div class="q1 foot"><button class="do" type="button" disabled={busy} title="Shift and Enter" onclick={() => more(pick ? [pick.id] : [])}>More…</button><span></span><button class="do" type="button" disabled={busy} onclick={close}>Cancel</button><button class="do main" type="button" disabled={busy} onclick={save}>{wrong.startsWith('It isn') ? 'Try again' : 'Save'}</button></div>
</dialog>
<style>
  dialog { width: min(440px, calc(100vw - 24px)); margin: max(12px, 12vh) auto auto; padding: 14px 16px 16px; border: 0; border-radius: calc(18px * var(--rs)); background: var(--bg2); color: var(--ink); box-shadow: 0 18px 60px #000a; }
  dialog::backdrop { background: #0006; }
  .q1 { display: flex; align-items: center; gap: 8px; }
  .q1 h2 { flex: 1; font-size: 19px; font-weight: 700; }
  .foot { margin-top: 14px; } .foot span { flex: 1; }
  input { width: 100%; height: 46px; margin-top: 8px; padding: 0 14px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 17px; }
  .hits1 { display: flex; flex-wrap: wrap; gap: 6px; min-height: 40px; margin-top: 10px; }
  .hits1 button { min-height: 40px; padding: 0 14px; border-radius: calc(10px * var(--rs)); background: var(--up); font-weight: 550; }
  .hits1 button[aria-selected=true] { background: var(--accent); color: var(--on); }
  .wrong { margin-top: 10px; }
  /* A phone's keyboard takes the lower half. */
  @media (max-width: 760px) { dialog { margin-top: max(12px, env(safe-area-inset-top)); } }
</style>
