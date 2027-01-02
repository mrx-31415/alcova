<script lang="ts">
  import { untrack } from 'svelte'
  import { num } from './lib/format'
  import { iconOf, toView } from './lib/mood'
  import { moods, type Draft, type Mood } from './lib/moods.svelte'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Icons from './Icons.svelte'
  import Shows from './Shows.svelte'
  /** My moods, and the one that is made or changed. */
  const at = $derived(app.path[1] ?? '')
  let d = $state<Draft | null>(null), wrong = $state(''), busy = $state(false), removing = $state<number | null>(null), gone = $state(false)
  // It opens with what the filter panel or Save as mood left for it, else with the mood as it is saved.
  $effect(() => {
    const id = at, known = moods.known
    untrack(() => {
      wrong = ''; gone = false; removing = null
      if (!id) { d = null; moods.draft = null; return }
      if (!known) return
      const waits = moods.draft; moods.draft = null
      if (waits && String(waits.id ?? 'new') === id) { d = waits; return }
      if (d && String(d.id ?? 'new') === id) return
      const m = moods.list.find(m => String(m.id) === id)
      d = id === 'new' ? { id: null, name: '', icon: null, guesses: true, view: toView({ only: [], never: [] }) } : m ? moods.draftOf(m) : null
      gone = !d
    })
  })
  let filter = $state<unknown>(null)
  async function act(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const save = (use: boolean) => act(async () => { const m = await moods.save(d!); if (use) await moods.choose(m.id); d = null; location.hash = use ? '#/scenes' : '#/moods' })
  const use = (m: Mood) => act(() => moods.choose(m.id === moods.current ? null : m.id))
  const ready = $derived(!!d?.name.trim() && !!filter && !busy)
</script>
<div class="moodp">
{#if d}
  <div class="head"><a class="sback2" href="#/moods" aria-label="All moods"><Icon name="back" /></a><h1>{d.id == null ? 'New mood' : 'Change mood'}</h1></div>
  <form onsubmit={e => { e.preventDefault(); if (ready) void save(d!.id == null) }}>
    <div class="sets">
      <div class="set1 tall"><div><h3>Name</h3></div><label class="fld"><input class="word" aria-label="Name of the mood" bind:value={d.name} maxlength="60" autocomplete="off" required /></label></div>
      <Icons bind:icon={d.icon} says="Shown at the top while you are in this mood." />
      <Shows {d} bind:filter />
    </div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    <div class="buttons">{#if d.id == null}<button class="do main" disabled={!ready}>Save and use</button><button class="do" type="button" disabled={!ready} onclick={() => save(false)}>Save</button>{:else}<button class="do main" disabled={!ready}>Save</button>{/if}<a class="do" href="#/moods">Cancel</a></div>
  </form>
{:else if gone}
  <div class="head"><a class="sback2" href="#/moods" aria-label="All moods"><Icon name="back" /></a><h1>Moods</h1></div><p class="end">This mood is no longer there.</p>
{:else if !at}
  <div class="head"><h1>Moods</h1></div>
  <p class="mock">A mood is a filter for all of Alcova at once. Every list, count and search follows it on this device, until you change it or the next morning.</p>
  {#if moods.list.length}<div class="sets">{#each moods.list as m (m.id)}
    <div class="set1 row1" class:tall={removing === m.id}><span class="micon"><Icon name={iconOf(m)} /></span><div class="mname"><h3 class="word">{m.name}</h3><p>{m.scenes == null ? 'This no longer works. Change it to use it again' : `${num(m.scenes)} ${m.scenes === 1 ? 'scene' : 'scenes'}`}{m.id === moods.current ? ', in use' : ''}</p></div>
      {#if removing === m.id}<div class="buttons" role="group" aria-label="Remove {m.name}?"><button class="do danger" disabled={busy} onclick={() => act(async () => { await moods.remove(m.id); removing = null })}>Remove this mood</button><button class="do" onclick={() => (removing = null)}>Keep it</button></div>
      {:else}<div class="buttons"><button class="do" disabled={busy || m.scenes == null} aria-pressed={m.id === moods.current} onclick={() => use(m)}>{m.id === moods.current ? 'Stop' : 'Use'}</button><a class="do" href="#/moods/{m.id}" aria-label="Change {m.name}">Change</a><button class="do" aria-label="Remove {m.name}" onclick={() => (removing = m.id)}>Remove</button></div>{/if}</div>
  {/each}</div>{/if}
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  <div class="buttons"><a class="do main" href="#/moods/new">Make a mood</a></div>
{/if}
</div>

<style>
  .moodp { max-width: 760px; margin: 0 auto; } .head { gap: 10px; } .sback2 { display: grid; place-items: center; width: 44px; height: 44px; margin-left: -10px; border-radius: 50%; } .sback2:hover { background: var(--up); }
  .buttons { margin-top: 16px; } .set1 .buttons { margin: 0; } .set1 > div:first-child { min-width: 0; } .row1 { align-items: center; gap: 14px; } .mname { flex: 1; min-width: 0; } .micon { display: grid; flex: none; }
  a.do { display: inline-grid; place-items: center; } .main { background: var(--accent); color: var(--on); }
  @media (max-width: 760px) { .row1 { flex-wrap: wrap; } .row1 .buttons { width: 100%; } }
</style>
