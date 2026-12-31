<script lang="ts">
  import { untrack } from 'svelte'
  import { api, Problem, type Schemas } from './lib/api'
  import { app } from './lib/state.svelte'
  /** Signs in a TV or another device that shows a code. */
  let { done }: { done: () => void } = $props()
  let code = $state(''), device = $state(''), note = $state(''), wrong = $state(''), busy = $state(false)
  const say = (e: unknown) => { wrong = e instanceof Problem && e.status === 404 ? 'No device shows this code. It may be too old: the device can show a new one' : (e as Error).message }
  async function look() {
    busy = true; wrong = note = device = ''
    try { device = (await api.get<Schemas['PairingDevice']>('/pairings/' + encodeURIComponent(code.trim()))).device } catch (e) { say(e) }
    busy = false
  }
  async function confirm() {
    busy = true; wrong = ''
    try { await api.post(`/pairings/${encodeURIComponent(code.trim())}/confirm`, undefined); note = `${device} is signed in as ${app.me?.name}`; code = ''; done() } catch (e) { say(e) }
    device = ''; busy = false
  }
  // The device's own link brings the code along. Whoever opened it still says yes.
  $effect(() => { const c = app.path[2] === 'pair' && app.path[3]; if (c) untrack(() => { code = c; look() }) })
</script>
<div class="set1 tall" id="s-pair"><div><h3>Sign in a device</h3><p>For an Alcova app that shows a code, such as on a TV.</p></div>
  {#if device}
    <p><b>{device}</b> wants to sign in as {app.me?.name}. It can then do everything you can. Only go on if the code is on a device in front of you.</p>
    <div class="mkkey"><button class="do main" data-main disabled={busy} onclick={confirm}>Sign in {device}</button><button class="do" onclick={() => { device = code = '' }}>Cancel</button></div>
  {:else}
    <form class="mkkey" onsubmit={e => { e.preventDefault(); look() }}><input aria-label="Code on the device" placeholder="Code on the device" autocomplete="off" autocapitalize="characters" spellcheck="false" bind:value={code} required maxlength="12" /><button class="do" disabled={busy}>Next</button></form>
  {/if}
  {#if wrong}<p class="wrong" role="alert">{wrong}.</p>{/if}{#if note}<p class="mock" role="status">{note}.</p>{/if}
</div>
