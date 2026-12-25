<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Lets the plugin that finds moments go through many scenes. It says how many first, and starts nothing until someone says so. */
  let { n, what, close, started }: { n: number; /** The scenes, a question that finds them, or a collection */ what: Record<string, unknown>; close: () => void; started: () => void } = $props()
  type Scanning = Schemas['Scanning']
  const maker = app.me?.made_by.find(m => m.kind === 'moments')
  let box = $state<HTMLDialogElement>(), s = $state<Scanning | null>(null), again = $state(false), most = $state<number | null>(null), busy = $state(false), wrong = $state('')
  $effect(() => { box?.showModal() })
  /** So many at a time: it passes over what it did, so the same again takes the next ones. */
  const some = $derived(most && most > 0 ? { limit: Math.floor(most) } : {})
  $effect(() => { let on = true; api.post<Scanning>('/moments/scan', { ...what, again, ...some, count: true }).then(x => { if (on) s = x }, e => { if (on) wrong = (e as Error).message }); return () => { on = false } })
  const scenes = (k: number) => `${num(k)} ${k === 1 ? 'scene' : 'scenes'}`
  const KEEP = { ask: 'What it finds waits in the scene until you add it.', sure: 'It adds what it is sure of. The rest waits in the scene.', all: 'It adds everything it finds. It can be undone.' }
  async function go() { if (busy) return; busy = true; wrong = ''; try { await api.post('/moments/scan', { ...what, again, ...some }); started() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
</script>
<dialog id="edit" class="scanm" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Run {maker?.name}">
  <div class="ehead"><h2>Run {maker?.name}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if s}
      <p class="big1">{s.queued ? s.queued === n ? `On ${scenes(n)}` : `On ${num(s.queued)} of ${scenes(n)}` : 'It went through all of these before'}</p>
      {#if s.without}<p class="hint2">{scenes(s.without)} {s.without === 1 ? 'has' : 'have'} no video it can go through.</p>{/if}
      {#if s.scanned}<label class="tick"><input type="checkbox" bind:checked={again} />Also the {scenes(s.scanned)} it did before</label>{/if}
      {#if n > 1}<label class="tick">At most<input type="number" inputmode="numeric" min="1" max={n} placeholder="All" aria-label="At most this many scenes" bind:value={most} />scenes this time</label>{#if most}<p class="hint2">The first in the list’s order that it hasn’t done and that aren’t waiting.</p>{/if}{/if}
      <p class="hint2">{KEEP[s.keep]}{#if app.me?.administrator}{' '}<a class="lnk" href="#/settings/plugins/{maker?.plugin}">Change this</a>{/if}</p>
      {#if s.left}<p class="hint2">{scenes(s.left)} {s.left === 1 ? 'is' : 'are'} waiting already. These come after.</p>{/if}
    {:else if !wrong}<p class="hint2">Counting</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" onclick={close}>Cancel</button><button class="do main" disabled={busy || !s?.queued} onclick={go}>Run{s?.queued ? ` on ${scenes(s.queued)}` : ''}</button></div>
</dialog>
<style>
  dialog#edit.scanm { height: fit-content; max-height: 92dvh; width: min(480px, calc(100vw - 24px)); max-width: none; margin: auto; border-radius: calc(18px * var(--rs)); }
  .big1 { margin: 4px 0 8px; font-size: 19px; font-weight: 650; }
  .tick { display: flex; align-items: center; gap: 10px; min-height: 44px; }
  .tick input[type=number] { width: 84px; height: 40px; padding: 0 10px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); font-size: 16px; appearance: textfield; }
  .tick input::-webkit-inner-spin-button { appearance: none; }
  .tick input[type=checkbox] { width: 20px; height: 20px; accent-color: var(--accent); }
</style>
