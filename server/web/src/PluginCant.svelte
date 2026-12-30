<script lang="ts">
  import { api, type Schemas } from './lib/api'
  /** Why a plugin can't start, in its own last words, what to do about it, and when it is tried again. The same in its settings and under Background work. */
  let { plugin, name, cant, stays = false, settings = false, after }: { plugin: string; name: string; cant: Schemas['Stuck']; /** It may run on this server only */ stays?: boolean; /** Shown elsewhere than in its settings, so it leads there */ settings?: boolean; after: () => unknown } = $props()
  let busy = $state(false), wrong = $state(''), now = $state(Date.now() / 1000)
  $effect(() => { const t = setInterval(() => (now = Date.now() / 1000), 5000); return () => clearInterval(t) })
  const where = $derived(cant.machine ? `on ${cant.machine}` : 'on this server')
  const why = $derived(/[.!?]$/.test(cant.why) ? cant.why : cant.why + '.')
  const next = $derived.by(() => {
    if (cant.asleep) return `${cant.machine} is asleep or off now, and isn’t woken for this. It is tried again when that is on, or when you press Try now.`
    if (cant.next == null) return `${cant.machine} tries to set it up again by itself, every ten minutes.`
    const s = cant.next - now
    return s <= 0 ? 'It is tried again with the next job.' : `Alcova tries again ${s < 60 ? 'in less than a minute' : `in about ${Math.round(s / 60)} ${Math.round(s / 60) === 1 ? 'minute' : 'minutes'}`}.`
  })
  const todo = $derived(cant.missing ? (cant.machine ? 'See what its setup needs there, or choose another place for it to run.' : stays ? 'Set it up here, or install it again.' : 'Set it up here, or let it run on a worker machine, which sets it up by itself.') : `Check its settings${stays ? ' or update it.' : ', update it, or choose another place for it to run.'}`)
  async function again() { busy = true; wrong = ''; try { await api.post(`/plugins/${plugin}/try`, {}); await after() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
</script>
<div class="cant" role="note"><p><b>{name} {cant.missing ? 'isn’t set up' : 'can’t start'} {where}, so its work waits</b><small>{why}</small>
  {#if cant.last}<small>The last thing it said: <q>{cant.last}</q></small>{/if}<small>{todo} {next} Nothing is lost.</small>{#if wrong}<small class="wrong" role="alert">{wrong}</small>{/if}</p>
  <span>{#if cant.next != null || cant.asleep}<button class="do" disabled={busy} onclick={again}>Try now</button>{/if}{#if settings}<a class="do" href="#/settings/plugins/{plugin}">Its settings</a>{/if}</span></div>
<style>
  .cant { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem 1rem; margin: .5rem 0; padding: .7rem .8rem; border-radius: .6rem; background: rgb(127 127 127 / .12); }
  .cant p { flex: 1 1 16rem; min-width: 0; margin: 0; }
  .cant b, .cant small { display: block; overflow-wrap: anywhere; }
  .cant small { margin-top: .2rem; }
  .cant span { display: flex; flex-wrap: wrap; gap: .5rem; }
</style>
