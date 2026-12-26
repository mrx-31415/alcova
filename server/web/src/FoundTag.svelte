<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { load } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  /** Which tag a plugin's word gets that has none yet, or one new tag for each of several words. */
  let { plugin, words, close, done }: { plugin: string; words: string[]; close: () => void; done: () => void } = $props()
  let box = $state<HTMLDialogElement>(), before = $state(0), added = $state(true), busy = $state(false), wrong = $state('')
  const one = $derived(words.length === 1)
  type Gave = Schemas['GaveTags']
  $effect(() => { box?.showModal(); untrack(() => { load().catch(() => {}); api.post<Gave>('/moments/found/tags', { words: Object.fromEntries(words.map(w => [w, null])), count: true }).then(r => (before = r.before), () => {}) }) })
  async function give(tag: number | null) {
    if (busy) return
    busy = true; wrong = ''
    try { await api.post<Gave>('/moments/found/tags', { words: Object.fromEntries(words.map(w => [w, tag])), added: added && before > 0 }); if (tag == null) load(true).catch(() => {}); done() }
    catch (e) { wrong = (e as Error).message; busy = false }
  }
</script>
<dialog class="ftag" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label={one ? `A tag for ${words[0]}` : `Tags for ${words.length} words`}>
  <div class="ehead"><h2>{one ? `A tag for ${words[0]}` : `Tags for ${words.length} words`}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <p>{one ? `Everything ${plugin} calls “${words[0]}” gets it, from now on too.` : `Makes the tags ${words.join(', ')}. What ${plugin} calls so gets them, from now on too.`}</p>
  {#if before}<label class="tick"><input type="checkbox" bind:checked={added} />Also {before === 1 ? 'the one' : `the ${before.toLocaleString('en')}`} already added without a tag</label>{/if}
  {#if one}<TagPick label="Use a tag you have" pick={give} />{/if}
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  <div class="tfoot"><button class="do" onclick={close}>Cancel</button><button class="do main" disabled={busy} onclick={() => give(null)}>{one ? `Make the tag ${words[0]}` : `Make ${words.length} tags`}</button></div>
</dialog>
<style>
  dialog { width: min(460px, calc(100vw - 24px)); max-height: calc(100dvh - 24px); overflow-y: auto; margin: auto; padding: 14px 18px 18px; border: 0; border-radius: calc(18px * var(--rs)); background: var(--bg2); color: var(--ink); box-shadow: 0 18px 60px #000a; }
  dialog::backdrop { background: #0008; } dialog[open] { display: grid; gap: 14px; align-content: start; }
  .ehead { padding: 0; } h2 { overflow-wrap: anywhere; } p { margin: 0; color: var(--dim); overflow-wrap: anywhere; } p.wrong { color: var(--bad); }
  dialog :global(.tpick input) { height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .tfoot { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; } .tfoot .main { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
</style>
