<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import NeedsOk from './NeedsOk.svelte'
  /** Makes many photos or covers sharper. It says how many first. What it makes is used as it comes, and the originals are kept. */
  let { n, of, what, close, started }: { n: number; of: 'performer' | 'scene'; /** Their ids, or a question that finds them */ what: Record<string, unknown>; close: () => void; started: (n: number) => void } = $props()
  let box = $state<HTMLDialogElement>(), s = $state<Schemas['BetterQueued'] | null>(null), small = $state(false), changed = $state(false), busy = $state(false), wrong = $state('')
  const by = app.me?.made_by.find(m => m.kind === 'better-picture')?.name
  const many = (k: number) => `${num(k)} ${of === 'scene' ? (k === 1 ? 'cover' : 'covers') : k === 1 ? 'photo' : 'photos'}`
  $effect(() => { box?.showModal() })
  const stuck = $derived(app.stuck('better-picture'))
  $effect(() => { if (stuck) return; let on = true; api.post<Schemas['BetterQueued']>(`/better-pictures/${of}`, { ...what, small, changed, count: true }).then(x => { if (!on) return; if (!s && !x.queued && x.changed) changed = true /* Only made ones: they were chosen to be made again */; else s = x }, e => { if (on) wrong = (e as Error).message }); return () => { on = false } })
  async function go() { if (busy) return; busy = true; wrong = ''; try { started((await api.post<Schemas['BetterQueued']>(`/better-pictures/${of}`, { ...what, small, changed })).queued) } catch (e) { wrong = (e as Error).message } finally { busy = false } }
</script>
<dialog id="edit" class="scanm" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Improve {of === 'scene' ? 'covers' : 'photos'}">
  <div class="ehead"><h2>Improve {of === 'scene' ? 'covers' : 'photos'}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if stuck}<NeedsOk of={stuck} {close} />
    {:else if s}
      <p class="big1">{s.queued ? (s.queued === n ? `Make ${many(n)} sharper` : `Make ${num(s.queued)} of ${many(n)} sharper`) : s.before ? (s.before === 1 ? 'It is sharper already' : 'They are sharper already') : 'Nothing to make sharper here'}</p>
      {#if small || (s.small && s.small < s.queued)}<label class="tick"><input type="checkbox" bind:checked={small} />Only the {num(s.small)} smaller than 700 pixels</label>{/if}
      {#if s.changed}<label class="tick"><input type="checkbox" bind:checked={changed} />Make {s.changed === 1 ? 'one' : num(s.changed)} again: the plugin changed since</label>{/if}
      {#if s.without}<p class="hint2">{num(s.without)} {s.without === 1 ? 'has' : 'have'} no {of === 'scene' ? 'cover' : 'photo'}.</p>{/if}
      {#if s.queued}<p class="hint2">Each is used as soon as {by} has made it. The originals are kept, and you can go back at any time.</p>{/if}
    {:else if !wrong}<p class="hint2">Counting</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" onclick={close}>Cancel</button><button class="do main" disabled={busy || !s?.queued} onclick={go}>Start</button></div>
</dialog>
<style>
  dialog#edit.scanm { height: fit-content; max-height: 92dvh; width: min(480px, calc(100vw - 24px)); max-width: none; margin: auto; border-radius: calc(18px * var(--rs)); }
  .big1 { margin: 4px 0 8px; font-size: 19px; font-weight: 650; }
  .tick { display: flex; align-items: center; gap: 10px; min-height: 44px; }
  .tick input[type=checkbox] { width: 20px; height: 20px; accent-color: var(--accent); }
</style>
