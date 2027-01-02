<script lang="ts">
  import { iconOf } from './lib/mood'
  import { moods } from './lib/moods.svelte'
  import { profiles } from './lib/profiles.svelte'
  import Icon from './Icon.svelte'
  /** The button in the bar and the list it opens: two presses, and everything that is listed follows. Who is watching stands above what they feel like.
   *  The button says the mood, or else shows the icon of the profile, if there are several: its name is in the list, as it took too much of the bar. */
  let wrong = $state(''), button = $state<HTMLButtonElement>(), menu = $state<HTMLElement>()
  const now = $derived(moods.now), me = $derived(profiles.several ? profiles.now : null), what = $derived(me ? 'Profile and mood' : 'Mood')
  const says = $derived([me && `Profile: ${me.name}`, now && `Mood: ${now.name}`].filter(Boolean).join(', ') || 'Mood'), face = (p: { icon?: string | null }) => (p.icon ? iconOf(p) : 'people')
  async function pick(id: number | null) {
    wrong = ''
    try { if (id !== moods.current) await moods.choose(id); menu?.hidePopover() } catch (e) { wrong = (e as Error).message }
  }
  async function turn(id: number) { wrong = ''; try { if (id !== profiles.current) await profiles.use(id); else menu?.hidePopover() } catch (e) { wrong = (e as Error).message } }
  // Under its button where there is a bar to hang from. On a phone it is a sheet above the dock.
  const place = (e: ToggleEvent) => {
    if (e.newState !== 'open' || !menu || !button) return
    wrong = ''; void moods.load(); profiles.load().catch(() => {})
    if (innerWidth <= 760) { menu.style.left = menu.style.top = ''; return }
    const r = button.getBoundingClientRect()
    menu.style.left = Math.max(12, Math.min(r.left, innerWidth - 300 - 12)) + 'px'; menu.style.top = r.bottom + 8 + 'px'
  }
</script>
<button class="icon moodb" class:on={!!now} class:alone={me && !now} popovertarget="moods" bind:this={button} aria-label={says} title={says}><Icon name={now || !me ? iconOf(now) : face(me)} />{#if now || !me}<span class="word">{now?.name ?? 'Mood'}</span>{/if}</button>
<div id="moods" popover bind:this={menu} onbeforetoggle={place} role="group" aria-label={what}>
  {#if me}<h2>Profile</h2>
    <div class="all profs">{#each profiles.list as p (p.id)}<button aria-pressed={p.id === me.id} onclick={() => turn(p.id)}><Icon name={face(p)} /><span class="word">{p.name}</span>{#if p.id === me.id}<Icon name="check" />{/if}</button>{/each}</div>
  {/if}
  <h2>Mood</h2>
  {#if moods.list.length}
    <div class="all">
      <button aria-pressed={!now} onclick={() => pick(null)}><Icon name="close" /><span>No mood</span>{#if !now}<Icon name="check" />{/if}</button>
      {#each moods.list as m (m.id)}<button aria-pressed={m.id === now?.id} disabled={m.scenes == null} onclick={() => pick(m.id)}><Icon name={iconOf(m)} /><span class="word">{m.name}{#if m.scenes == null}<small>Has to be changed first</small>{/if}</span>{#if m.id === now?.id}<Icon name="check" />{/if}</button>{/each}
    </div>
    <a href="#/moods" onclick={() => menu?.hidePopover()}><Icon name="pen" /><span>Change moods</span></a>
  {:else}
    <p>A mood is a filter for all of Alcova at once: every list, count and search follows it.</p>
    <a href="#/moods/new" onclick={() => { moods.draft = null; menu?.hidePopover() }}><Icon name="plus" /><span>Make a mood</span></a>
  {/if}
  {#if me && profiles.manages}<a class="next" href="#/settings/profiles" onclick={() => menu?.hidePopover()}><Icon name="people" /><span>Change profiles</span></a>{/if}
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
</div>

<style>
  .moodb { flex: none; max-width: 170px; } .moodb span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .moodb.alone { width: 40px; padding: 0; justify-content: center; }
  .moodb.on { background: var(--accent); color: var(--on); }
  #moods { position: fixed; inset: 76px auto auto 12px; width: 300px; max-height: calc(100dvh - 96px); overflow-y: auto; margin: 0; padding: 8px; border: 0; border-radius: calc(18px * var(--rs)); background: var(--bg2); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line), 0 20px 60px #0008; }
  h2 { padding: 8px 12px 4px; font-size: 13px; font-weight: 600; color: var(--dim); }
  #moods :is(button, a) { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 4px 12px; border-radius: calc(12px * var(--rs)); text-align: left; font-weight: 600; }
  #moods :is(button, a):hover { background: var(--up); } #moods button:disabled { opacity: .55; }
  #moods button span { flex: 1; min-width: 0; overflow-wrap: anywhere; } small { display: block; font-size: 13px; font-weight: 450; color: var(--dim); }
  #moods :global(svg) { flex: none; width: 20px; height: 20px; } #moods button[aria-pressed=true] { background: var(--up); } #moods button[aria-pressed=true] :global(svg:last-child) { color: var(--accent); }
  .all { padding-bottom: 8px; border-bottom: 1px solid var(--line); } .profs { margin-bottom: 8px; } #moods a { margin-top: 8px; color: var(--dim); } #moods .next { margin-top: 0; } p { padding: 2px 12px 6px; color: var(--dim); text-wrap: pretty; } .wrong { margin: 8px 4px 4px; padding: 10px 12px; }
  @media (max-width: 1365px) { .moodb { width: 40px; padding: 0; justify-content: center; } .moodb span { display: none; } }
  @media (max-width: 760px) { #moods { inset: auto 12px calc(84px + env(safe-area-inset-bottom)) 12px; width: auto; max-height: calc(100dvh - 104px - env(safe-area-inset-bottom)); } }
</style>
