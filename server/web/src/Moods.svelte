<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { parts, type Chip } from './lib/filter'
  import { num } from './lib/format'
  import { filterOf, iconOf, ICONS, says, simple, toView } from './lib/mood'
  import { moods, type Draft, type Mood } from './lib/moods.svelte'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import MoodList from './MoodList.svelte'
  /** My moods, and the one that is made or changed. */
  const at = $derived(app.path[1] ?? '')
  let d = $state<Draft | null>(null), wrong = $state(''), busy = $state(false), count = $state<number | null>(null), removing = $state<number | null>(null), gone = $state(false)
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
  const lists = $derived(d ? simple(d.view) : null), filter = $derived(d && says(d.view) ? filterOf(d.view) : null)
  const put = (only: Chip[], never: Chip[]) => { if (d) d.view = toView({ only, never }) }
  let turn = 0
  $effect(() => {
    const body = filter && JSON.stringify({ filter, guesses: d!.guesses }), me = ++turn
    if (!body) { count = null; return }
    const t = setTimeout(async () => { try { const n = (await api.post<Schemas['MoodCount']>('/me/moods/count', JSON.parse(body))).scenes; if (me === turn) { count = n; wrong = '' } } catch (e) { if (me === turn) { count = null; wrong = (e as Error).message } } }, 120)
    return () => clearTimeout(t)
  })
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
      <div class="set1 tall"><div><h3>Icon</h3><p>Shown at the top while you are in this mood.</p></div><div class="icons" role="group" aria-label="Icon">{#each [[null, 'The one for moods'], ...Object.entries(ICONS)] as [icon, label] (icon)}<button type="button" aria-pressed={d.icon === icon} aria-label={label} title={label} onclick={() => (d!.icon = icon)}><Icon name={iconOf({ icon })} /></button>{/each}</div></div>
      {#if lists}{@const taken = [...lists.only, ...lists.never]}
        <MoodList label="Only" says="Shows only scenes with any of these. Leave it empty for no limit." chips={lists.only} not={false} {taken} change={l => put(l, lists.never)} />
        <MoodList label="Never" says="Leaves out every scene with any of these, wherever in it they are." chips={lists.never} not={true} {taken} change={l => put(lists.only, l)} />
      {:else}
        <div class="set1 tall"><div><h3>What it shows</h3><p>This says more than Only and Never can show.</p></div>
          <div class="says">{#each d.view.sets.filter(s => parts(s).length) as s, i (i)}{#if i}<b>or</b>{/if}<ul>{#each parts(s) as p (p.key)}<li class="word">{p.not ? 'Not ' : ''}{p.text}</li>{/each}</ul>{/each}</div></div>
      {/if}
      <div class="set1"><div><h3>More ways to choose</h3><p>Length, date, ratings, groups of all, any and not: everything the filters have.</p></div><button class="do" type="button" onclick={() => moods.open(d!)}>Open the filters</button></div>
      <div class="set1"><div><h3>Be careful with guesses</h3><p>Also leaves out a scene when a plugin found something in it that this mood leaves out, and nobody answered yet.</p></div><button class="flip" type="button" role="switch" aria-checked={d.guesses} aria-label="Be careful with guesses" onclick={() => (d!.guesses = !d!.guesses)}><i></i></button></div>
    </div>
    <p class="left" role="status">{#if !filter}Choose something for Only or Never{:else if count != null}Leaves {num(count)} {count === 1 ? 'scene' : 'scenes'}{/if}</p>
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
  .left { min-height: 24px; margin: 16px 2px 12px; font-weight: 600; } .buttons { margin-top: 16px; } .set1 .buttons { margin: 0; } .set1 > div:first-child { min-width: 0; } .row1 { align-items: center; gap: 14px; } .mname { flex: 1; min-width: 0; } .micon { display: grid; flex: none; }
  .icons { display: grid; grid-template-columns: repeat(auto-fill, minmax(44px, 1fr)); gap: 4px; width: 100%; } .icons button { display: grid; place-items: center; height: 44px; border-radius: calc(12px * var(--rs)); color: var(--dim); } .icons button:hover { background: var(--up); color: var(--ink); } .icons button[aria-pressed=true] { background: var(--accent); color: var(--on); } h3 { overflow-wrap: anywhere; }
  a.do { display: inline-grid; place-items: center; } .main { background: var(--accent); color: var(--on); }
  .says { display: grid; gap: 6px; } .says ul { margin: 0; padding-left: 20px; } .says li { overflow-wrap: anywhere; } .says b { color: var(--dim); }
  @media (max-width: 760px) { .row1 { flex-wrap: wrap; } .row1 .buttons { width: 100%; } }
</style>
