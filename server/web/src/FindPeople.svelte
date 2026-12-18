<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Finding details for many performers: which parts may be filled in, and whether what came from a database is brought up to date. */
  let { n, ask, started, close }: { n: number; ask: Record<string, unknown>; started: (n: number) => void; close: () => void } = $props()
  const FIELDS: [string, string][] = [['about', 'Birth, country and the like'], ['looks', 'Looks and measurements'], ['aliases', 'Other names'], ['links', 'Links'], ['photo', 'Photo']]
  let off = $state<string[]>([]), refresh = $state(true), wrong = $state(''), busy = $state(false)
  let box = $state<HTMLDialogElement>()
  $effect(() => { box?.showModal() })
  async function start() {
    busy = true; wrong = ''
    try { started((await api.post<Schemas['HowManyPeople']>('/performers/find-details', { ...ask, want: { fields: FIELDS.map(f => f[0]).filter(f => !off.includes(f)), refresh } })).performers) }
    catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>
<dialog id="edit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Find details">
  <div class="ehead"><h2>Find details for {num(n)} {n === 1 ? 'performer' : 'performers'}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <section class="fa"><h3>Fill in</h3><div class="sug">{#each FIELDS as [k, t] (k)}{@const on = !off.includes(k)}<button type="button" aria-pressed={on} onclick={() => (off = on ? [...off, k] : off.filter(x => x !== k))}>{#if on}<Icon name="check" />{/if}{t}</button>{/each}</div></section>
    <section class="fa"><h3>What came from a database before</h3><div class="seg" role="group" aria-label="What came from a database before">{#each [[true, 'Bring up to date'], [false, 'Leave as it is']] as const as [k, t] (t)}<button type="button" aria-pressed={refresh === k} onclick={() => (refresh = k)}>{t}</button>{/each}</div></section>
    <section class="fa"><h3>Only certain matches are used</h3><p>The entry someone is linked to, or else the only one with their name whose birthdate fits. What you typed yourself stays. Others wait in each performer’s editor, under Find details. The whole run can be undone, or one performer at a time.</p></section>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || off.length === FIELDS.length} onclick={start}>Start</button></div>
</dialog>
