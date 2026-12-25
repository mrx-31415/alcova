<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Lets the plugin that finds moments go through many scenes. It says how many first, and starts nothing until someone says so. */
  let { n, what, close, started }: { n: number; /** The scenes, a question that finds them, or a collection */ what: Record<string, unknown>; close: () => void; started: () => void } = $props()
  type Scanning = Schemas['Scanning']
  const maker = app.me?.made_by.find(m => m.kind === 'moments')
  let box = $state<HTMLDialogElement>(), s = $state<Scanning | null>(null), again = $state(false), busy = $state(false), wrong = $state('')
  $effect(() => { box?.showModal() })
  $effect(() => { let on = true; api.post<Scanning>('/moments/scan', { ...what, again, count: true }).then(x => { if (on) s = x }, e => { if (on) wrong = (e as Error).message }); return () => { on = false } })
  const scenes = (k: number) => `${num(k)} ${k === 1 ? 'scene' : 'scenes'}`
  const KEEP = { ask: 'What it finds waits in the scene until you add it.', sure: 'It adds what it is sure of. The rest waits in the scene.', all: 'It adds everything it finds. It can be undone.' }
  async function go() { if (busy) return; busy = true; wrong = ''; try { await api.post('/moments/scan', { ...what, again }); started() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
</script>
<dialog id="edit" class="scanm" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Scan with {maker?.name}">
  <div class="ehead"><h2>Scan with {maker?.name}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if s}
      <p class="big1">{s.queued ? s.queued === n ? `${scenes(n)} to scan` : `${num(s.queued)} of ${scenes(n)} to scan` : 'Nothing left to scan here'}</p>
      {#if s.without}<p class="hint2">{scenes(s.without)} {s.without === 1 ? 'has' : 'have'} no video that can be scanned.</p>{/if}
      {#if s.scanned}<label class="tick"><input type="checkbox" bind:checked={again} />Also scan the {scenes(s.scanned)} it did before</label>{/if}
      <p class="hint2">{KEEP[s.keep]}{#if app.me?.administrator}{' '}<a class="lnk" href="#/settings/plugins/{maker?.plugin}">Change this</a>{/if}</p>
      {#if s.left}<p class="hint2">{scenes(s.left)} {s.left === 1 ? 'is' : 'are'} waiting already. These come after.</p>{/if}
    {:else if !wrong}<p class="hint2">Counting</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" onclick={close}>Cancel</button><button class="do main" disabled={busy || !s?.queued} onclick={go}>Scan {s?.queued ? scenes(s.queued) : ''}</button></div>
</dialog>
<style>
  dialog#edit.scanm { height: fit-content; max-height: 92dvh; width: min(480px, calc(100vw - 24px)); max-width: none; margin: auto; border-radius: calc(18px * var(--rs)); }
  .big1 { margin: 4px 0 8px; font-size: 19px; font-weight: 650; }
  .tick { display: flex; align-items: center; gap: 10px; min-height: 44px; }
  .tick input { width: 20px; height: 20px; accent-color: var(--accent); }
</style>
