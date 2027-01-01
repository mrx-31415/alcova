<script lang="ts">
  import { api, type Schemas } from './lib/api'
  /** A plugin training its own model: starting it, how far it is, and stopping it. */
  let { plugin, busy }: { plugin: Schemas['Plugin']; busy: boolean } = $props()
  let t = $state.raw<Schemas['Training'] | null>(null), wrong = $state(''), asked = $state(false), gone = false, timer = 0
  const at = $derived(`/plugins/${plugin.id}/training`)
  const HELD: Record<Schemas['Held'], string> = { off: 'It waits until the plugin is on', no_machine: 'It waits: no machine is chosen for it', asleep: 'It waits: the machine it runs on is asleep or off', cant_start: 'It waits: the plugin can’t start' }
  // It takes hours, so there is no hurry in asking.
  async function read() { if (gone) return; try { t = await api.get<Schemas['Training']>(at); wrong = '' } catch (e) { wrong = (e as Error).message } clearTimeout(timer); if (!gone && t && t.state !== 'no') timer = window.setTimeout(read, 3000) }
  async function ask(f: () => Promise<unknown>) { asked = true; wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } finally { asked = false } }
  $effect(() => { gone = false; read(); return () => { gone = true; clearTimeout(timer) } })
  const far = $derived(t?.done ? `, ${Math.floor(t.done * 100)}%` : '')
</script>
{#if t}<div class="lines"><div class="wrap1" id="s-{plugin.id}..training"><span><b>Train its model</b>
  {#if t.state === 'no'}<small>It can take hours. It only runs while its computer has nothing else to do, and goes on by itself</small>
  {:else}<small role="status">{t.held ? HELD[t.held] : t.paused ? 'It waits: background work is paused' : t.state === 'waiting' ? 'It waits for its turn' : `${t.note ?? 'Starting'}${t.machine ? ` on ${t.machine}` : ''}`}{far}</small>{/if}
  {#if t.error && t.state === 'no'}<small class="cant1">It ended early: {t.error}</small>{/if}{#if wrong}<small class="cant1" role="alert">{wrong}</small>{/if}</span>
  {#if t.state === 'no'}<button class="do" disabled={busy || asked} onclick={() => ask(() => api.post(at, {}))}>Start</button>
  {:else}<button class="do" disabled={asked} onclick={() => ask(() => api.delete(at))}>Stop</button>{/if}</div></div>{/if}
