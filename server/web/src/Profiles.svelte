<script lang="ts">
  import { untrack } from 'svelte'
  import { num } from './lib/format'
  import { iconOf, toView } from './lib/mood'
  import { moods, type Draft } from './lib/moods.svelte'
  import { profiles, type Profile } from './lib/profiles.svelte'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Icons from './Icons.svelte'
  import Shows from './Shows.svelte'
  /** Switching to another profile, for everyone, and making and changing them where that can be done. */
  const at = $derived(app.path[2] === 'new' || /^\d+$/.test(app.path[2] ?? '') ? app.path[2] : '')
  let d = $state<Draft | null>(null), filter = $state<unknown>(null), wrong = $state(''), busy = $state(false), removing = $state<number | null>(null)
  async function act(f: () => Promise<unknown>) { busy = true; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  void act(() => profiles.load())
  // It opens with what the filter panel left for it, else with the profile as it is saved.
  $effect(() => {
    const id = at, known = profiles.known && profiles.manages
    untrack(() => {
      wrong = ''; removing = null
      if (!id || !known) { d = null; return }
      const waits = moods.draft; moods.draft = null
      if (waits?.profile && String(waits.id ?? 'new') === id) { d = waits; return }
      const p = profiles.list.find(p => String(p.id) === id)
      d = p ? profiles.draftOf(p) : id === 'new' ? { id: null, name: '', icon: null, guesses: true, view: toView({ only: [], never: [] }), profile: { edits: false, copy: true } } : null
    })
  })
  const mine = $derived(d?.id != null && d.id === profiles.current)
  const save = () => act(async () => { const v = $state.snapshot(d!.view); await profiles.save($state.snapshot(d!) as Draft, $state.snapshot(filter), { view: { sets: v.sets, cur: v.cur } }); location.hash = '#/settings/profiles' })
  const about = (p: Profile) => [p.id === profiles.current ? 'This device is in it' : '', p.limit ? p.limit.scenes == null ? 'Its limit no longer works, so nothing is shown in it' : `${num(p.limit.scenes)} ${p.limit.scenes === 1 ? 'scene' : 'scenes'}` : profiles.manages ? 'Everything you see' : '', p.edits === false ? 'no editing' : ''].filter(Boolean).join(' · ')
</script>
{#if d}{@const p = d.profile!}
  <h2>{d.id == null ? 'New profile' : 'Change profile'}</h2>
  <form onsubmit={e => { e.preventDefault(); if (d?.name.trim() && !busy) void save() }}>
    <div class="sets">
      <div class="set1 tall"><div><h3>Name</h3><p>Anyone who uses a device in this profile can see it.</p></div><label class="fld"><input class="word" aria-label="Name of the profile" bind:value={d.name} maxlength="60" autocomplete="off" required /></label></div>
      <Icons bind:icon={d.icon} says="Shown in the list of profiles." none="people" />
      {#if !mine}
        <Shows {d} bind:filter empty="No limit: everything you see is in it" />
        <div class="set1"><div><h3>Allow changes</h3><p>Lets someone in this profile change scenes, tags and the rest of the library. Your settings for the library stay out of it.</p></div><button class="flip" type="button" role="switch" aria-checked={p.edits} aria-label="Allow changes" onclick={() => (p.edits = !p.edits)}><i></i></button></div>
        {#if d.id == null}<div class="set1"><div><h3>Start with your taste</h3><p>Copies your ratings, favourites and picks, of what is in this profile. After that each goes its own way.</p></div><button class="flip" type="button" role="switch" aria-checked={p.copy} aria-label="Start with your taste" onclick={() => (p.copy = !p.copy)}><i></i></button></div>{/if}
      {/if}
    </div>
    {#if mine}<p class="mock">This device is in this profile. To limit it, switch to another one first.</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    <div class="buttons"><button class="do main" disabled={!d.name.trim() || busy}>Save</button><a class="do" href="#/settings/profiles">Cancel</a></div>
  </form>
{:else}
  <h2>Profiles</h2><p class="scope">Each has its own history, ratings and moods</p>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  <div class="sets" id="s-switch"><h3 class="swh">Switch profile</h3>{#each profiles.list as p (p.id)}
    <div class="set1 row1" class:tall={removing === p.id}><span class="micon"><Icon name={p.icon ? iconOf(p) : 'people'} /></span><div class="mname"><h3 class="word">{p.name}</h3><p>{about(p)}</p></div>
      {#if removing === p.id}<div class="buttons" role="group" aria-label="Remove {p.name}?"><p>Its history, ratings and moods go too. Devices that are in it open in yours, with everything you see.</p><button class="do danger" disabled={busy} onclick={() => act(async () => { await profiles.remove(p.id); removing = null })}>Remove this profile</button><button class="do" onclick={() => (removing = null)}>Keep it</button></div>
      {:else}<div class="buttons">{#if p.id !== profiles.current}<button class="do" disabled={busy} aria-label="Switch to {p.name}" onclick={() => act(() => profiles.use(p.id))}>Switch</button>{/if}{#if profiles.manages}<a class="do" href="#/settings/profiles/{p.id}" aria-label="Change {p.name}">Change</a>{#if p.id !== profiles.current}<button class="do" aria-label="Remove {p.name}" onclick={() => (removing = p.id)}>Remove</button>{/if}{/if}</div>{/if}</div>
  {/each}</div>
  <p class="mock">Switching is for this device only. It stays in that profile until you switch again.</p>
  {#if profiles.manages}<div class="buttons" id="s-make"><a class="do main" href="#/settings/profiles/new">Make a profile</a></div>{/if}
{/if}

<style>
  .swh { padding: 14px 0 2px; }
  .buttons { margin-top: 16px; } .set1 .buttons { margin: 0; } .buttons p { flex-basis: 100%; } .set1 > div:first-child { min-width: 0; } .row1 { align-items: center; gap: 14px; } .mname { flex: 1; min-width: 0; } .micon { display: grid; flex: none; }
  a.do { display: inline-grid; place-items: center; } .main { background: var(--accent); color: var(--on); } .mock { margin-top: 14px; }
  @media (max-width: 760px) { .row1 { flex-wrap: wrap; } .row1 .buttons { width: 100%; } }
</style>
