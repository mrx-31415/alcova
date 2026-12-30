<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Makes many photos or covers sharper. It says how many first. What it makes waits to be looked through. */
  let { n, of, what, close, started }: { n: number; of: 'performer' | 'scene'; /** Their ids, or a question that finds them */ what: Record<string, unknown>; close: () => void; started: (n: number) => void } = $props()
  let box = $state<HTMLDialogElement>(), s = $state<Schemas['BetterQueued'] | null>(null), small = $state(false), again = $state(false), busy = $state(false), wrong = $state('')
  const by = app.me?.made_by.find(m => m.kind === 'better-picture')?.name
  const many = (k: number) => `${num(k)} ${of === 'scene' ? (k === 1 ? 'cover' : 'covers') : k === 1 ? 'photo' : 'photos'}`
  $effect(() => { box?.showModal() })
  $effect(() => { let on = true; api.post<Schemas['BetterQueued']>(`/better-pictures/${of}`, { ...what, small, again, count: true }).then(x => { if (!on) return; if (!s && !x.queued && x.before) again = true /* Only made ones: they were chosen to be made again */; else s = x }, e => { if (on) wrong = (e as Error).message }); return () => { on = false } })
  async function go() { if (busy) return; busy = true; wrong = ''; try { started((await api.post<Schemas['BetterQueued']>(`/better-pictures/${of}`, { ...what, small, again })).queued) } catch (e) { wrong = (e as Error).message } finally { busy = false } }
</script>
<dialog id="edit" class="scanm" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Improve {of === 'scene' ? 'covers' : 'photos'}">
  <div class="ehead"><h2>Improve {of === 'scene' ? 'covers' : 'photos'}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if s}
      <p class="big1">{s.queued ? (s.queued === n ? `Make ${many(n)} sharper` : `Make ${num(s.queued)} of ${many(n)} sharper`) : 'Nothing to make sharper here'}</p>
      {#if small || (s.small && s.small < s.queued)}<label class="tick"><input type="checkbox" bind:checked={small} />Only the {num(s.small)} smaller than 700 pixels</label>{/if}
      {#if s.before}<label class="tick"><input type="checkbox" bind:checked={again} />Make {s.before === 1 ? 'the one' : `the ${num(s.before)}`} from before again</label>{/if}
      {#if again && s.kept}<p class="hint2">{s.kept === 1 ? 'One you kept goes' : `${num(s.kept)} you kept go`} back to the original until you have looked.</p>{/if}
      {#if s.without}<p class="hint2">{num(s.without)} {s.without === 1 ? 'has' : 'have'} no {of === 'scene' ? 'cover' : 'photo'}.</p>{/if}
      <p class="hint2">{again && s.kept ? 'Nothing else changes' : 'Nothing changes'} until you have looked through what {by} made.</p>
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
