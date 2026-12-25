<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  import { begin, counted, saw, seen } from './lib/walk.svelte'
  import { app } from './lib/state.svelte'
  /** How many scenes the plugin that finds moments still has to go through, and a way to stop. After that, what it found. */
  let { turn = 0 }: { /** Changes when more were added */ turn?: number } = $props()
  let s = $state<Schemas['Scanning'] | null>(null)
  const on = $derived(!!app.me?.can_edit && app.me.made_by.some(m => m.kind === 'moments'))
  async function read() { if (!on || document.hidden) return; try { s = await api.get<Schemas['Scanning']>('/moments/scan') } catch { /* asked again with the next change */ } }
  $effect(() => { void app.work; void turn; void on; untrack(read) })
  $effect(() => { if (!s?.left) return; const t = setInterval(read, 3000); return () => clearInterval(t) })
  // Asked once there is nothing left to go through, not with every change meanwhile.
  let found = $state.raw<Schemas['FoundWaiting'] | null>(null)
  const idle = $derived(s != null && !!s.plugin && !s.left)
  $effect(() => { found = null; if (!idle) return; let on = true; api.get<Schemas['FoundWaiting']>('/moments/found?limit=0&ids=true').then(r => { if (on && r.total && (r.at ?? 0) > seen()) found = r }, () => {}); return () => { on = false } })
  const close = () => { saw(found?.at); found = null }
  const go = () => { const ids = found!.ids!; close(); begin(ids); location.hash = `#/scene/${ids[0]}/found` }
  async function stop() { s = await api.remove<Schemas['Scanning']>('/moments/scan') }
</script>
{#if s?.left}<div class="strip" role="status"><span>{s.plugin} has {num(s.left)} {s.left === 1 ? 'scene' : 'scenes'} left to go through</span>{#if s.left > 1}<button class="do" onclick={stop}>Stop</button>{/if}</div>
{:else if found}<div class="strip" role="status"><span>{found.plugin} found {counted(found.moments, found.tags)} in {num(found.total)} {found.total === 1 ? 'scene' : 'scenes'}</span><button class="do" onclick={go}>{found.total === 1 ? 'Look at it' : 'Go through them'}</button>{#if found.total > 1}<a class="do" href="#/results">See all</a>{/if}<button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>{/if}
