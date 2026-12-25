<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  /** How many scenes the plugin that finds moments still has to go through, and a way to stop. Nothing while there are none. */
  let { turn = 0 }: { /** Changes when more were added */ turn?: number } = $props()
  let s = $state<Schemas['Scanning'] | null>(null)
  const on = $derived(!!app.me?.can_edit && app.me.made_by.some(m => m.kind === 'moments'))
  async function read() { if (!on || document.hidden) return; try { s = await api.get<Schemas['Scanning']>('/moments/scan') } catch { /* asked again with the next change */ } }
  $effect(() => { void app.work; void turn; void on; untrack(read) })
  $effect(() => { if (!s?.left) return; const t = setInterval(read, 3000); return () => clearInterval(t) })
  async function stop() { s = await api.remove<Schemas['Scanning']>('/moments/scan') }
</script>
{#if s?.left}<div class="strip" role="status"><span>{s.plugin} has {num(s.left)} {s.left === 1 ? 'scene' : 'scenes'} left to go through</span>{#if s.left > 1}<button class="do" onclick={stop}>Stop</button>{/if}</div>{/if}
