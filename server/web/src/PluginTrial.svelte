<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ago } from './lib/format'
  import { called, grid, inWords, isSet, takes } from './lib/plugins'
  /** Trying how fast a plugin is with each choice, where it runs, and taking one of them. */
  let { plugin, busy, use, trial = $bindable(null) }: { plugin: Schemas['Plugin']; busy: boolean; /** How it goes, for who shows it elsewhere too */ trial?: Schemas['Trial'] | null; /** Gives back what went wrong, if anything did. */ use: (settings: Record<string, unknown>) => Promise<string> } = $props()
  let wrong = $state(''), asked = $state(false), gone = false
  const at = $derived(`/plugins/${plugin.id}/trial`)
  const HELD: Record<Schemas['Held'], string> = { off: 'It waits until the plugin is on', no_machine: 'It waits: no machine is chosen for it', asleep: 'It waits: the machine it runs on is asleep or off', cant_start: 'It waits: the plugin can’t start' }
  async function read() { if (gone) return; try { trial = await api.get<Schemas['Trial']>(at); wrong = '' } catch (e) { wrong = (e as Error).message } again() }
  let timer = 0
  const again = () => { clearTimeout(timer); if (!gone && trial && trial.state !== 'no') timer = window.setTimeout(read, 1500) }
  async function ask(f: () => Promise<unknown>) { asked = true; wrong = ''; try { await f(); await read() } catch (e) { wrong = (e as Error).message } finally { asked = false } }
  $effect(() => { gone = false; read(); return () => { gone = true; clearTimeout(timer) } })
  const now = $derived(plugin.settings as Record<string, unknown>)
  const set = (o: Schemas['TriedChoice']) => o.settings as Record<string, unknown>
  // Said where it was pressed: the page's own message is at its top, out of sight.
  let said = $state<{ machine: string; text: string; bad: boolean } | null>(null)
  async function take(t: Schemas['Tried'], o: Schemas['TriedChoice']) {
    const bad = await use(set(o))
    said = { machine: t.machine ?? '', bad: !!bad, text: bad || `Set: ${inWords(set(o)).replace(/^./, c => c.toLowerCase())}. It counts from the next scene on` }
  }
</script>
{#if trial}<div class="lines">
  <div class="wrap1" id="s-{plugin.id}..speed"><span><b>What suits this hardware</b>
    {#if trial.state === 'no'}<small>{trial.tried.length ? 'Try again after a change, such as a new graphics card' : 'It tries its choices for a few seconds each with one of your videos, and suggests one. The first time it may have to fetch files'}</small>
    {:else}<small role="status">{trial.held ? HELD[trial.held] : trial.state === 'waiting' ? 'It is next' : `${trial.note ?? 'Starting'}${trial.done ? `, ${Math.floor(trial.done * 100)}%` : ''}`}</small>{/if}
    {#if trial.error && trial.state === 'no'}<small class="cant1">The last try didn’t work: {trial.error}</small>{/if}{#if wrong}<small class="cant1" role="alert">{wrong}</small>{/if}</span>
    {#if trial.state === 'no'}<button class="do" class:main={!trial.tried.length} disabled={busy || asked} onclick={() => ask(() => api.post(at, {}))}>{trial.tried.length ? 'Try again' : 'Try the speed'}</button>
    {:else}<button class="do" disabled={asked} onclick={() => ask(() => api.delete(at))}>Stop</button>{/if}</div>
  {#each trial.tried as t (t.machine ?? '')}{@const best = t.options[t.suggested]}{@const g = grid(t.options)}
    <div class="wrap1 tried1" data-tried={t.machine ?? ''}><span><b>{inWords(set(best))}</b><small>Suggested for {t.machine ?? 'this server'}, {ago(t.at)}. With {t.with}, an hour of video takes about {takes(best.seconds)}</small></span>
      {#if isSet(now, set(best))}<i class="using1">In use</i>{:else}<button class="do main" disabled={busy} onclick={() => take(t, best)}>Use this</button>{/if}
      {#if said?.machine === (t.machine ?? '')}<p class="said1" class:wrong={said.bad} role={said.bad ? 'alert' : 'status'}>{said.text}</p>
      {:else if g && t.options.length > 1}<p class="said1 hint1">For an hour of video. Tap a time to use that choice</p>{/if}
      {#if g && t.options.length > 1}<table aria-label="How long an hour of video takes">
        <thead><tr><th scope="col">{called(g.down)}</th>{#each g.cols as c (c)}<th scope="col">{g.across ? c : 'Time'}</th>{/each}</tr></thead>
        <tbody>{#each g.rows as r (r.name)}<tr><th scope="row">{r.name}</th>{#each r.cells as o, i (i)}<td>{#if o}<button aria-pressed={isSet(now, set(o))} aria-label={`${inWords(set(o))}: ${takes(o.seconds)}${o === best ? ', suggested' : ''}`} disabled={busy} onclick={() => take(t, o)}>{takes(o.seconds)}{#if o === best}<small>suggested</small>{/if}</button>{:else}<span title="Not tried, as it would be slow">–</span>{/if}</td>{/each}</tr>{/each}</tbody></table>
      {:else if t.options.length > 1}<details><summary>All it tried</summary><ul>{#each t.options as o, i (i)}<li><button aria-pressed={isSet(now, set(o))} disabled={busy} onclick={() => take(t, o)}><span>{inWords(set(o))}</span><span>{takes(o.seconds)}</span></button></li>{/each}</ul></details>{/if}</div>
  {/each}
</div>{/if}
