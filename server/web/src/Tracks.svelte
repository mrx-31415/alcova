<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { time } from './lib/format'
  import { app } from './lib/state.svelte'
  /** What a plugin saw over the whole video: a row for each thing, with its stretches and how sure it was in between. */
  let { scene, length, video, seek, skip, again }: { scene: number; length: number; video?: HTMLVideoElement; seek: (t: number) => void; /** Hears where the intro ends */ skip: (t: number | null) => void; /** Changes when the plugin has looked again */ again: number } = $props()
  type Tracks = Schemas['Tracks']
  const FEW = 6
  let t = $state.raw<Tracks | null>(null), all = $state(false), choosing = $state(false), wrong = $state(''), busy = $state(false), at = $state(0)
  const read = async () => { try { t = await api.get<Tracks>(`/scenes/${untrack(() => scene)}/tracks`); skip(t.skip ?? null) } catch { /* the page works without them */ } }
  $effect(() => { void again; untrack(read) })
  // Those with something to see, in the order they come.
  const rows = $derived((t?.rows ?? []).filter(r => r.blocks.length || r.first != null).sort((a, b) => (a.first ?? 1e9) - (b.first ?? 1e9)))
  const shown = $derived(all || choosing ? rows : rows.slice(0, FEW))
  $effect(() => { const v = video; if (!v || !rows.length) return; const go = () => (at = v.currentTime); go(); v.addEventListener('timeupdate', go); v.addEventListener('seeking', go); return () => { v.removeEventListener('timeupdate', go); v.removeEventListener('seeking', go) } })
  const name = (r: Tracks['rows'][number]) => r.tag?.name ?? r.label
  /** The scores as one shape, so a row is a single thing to draw. */
  function shape(r: Tracks['rows'][number], step: number) {
    let d = '', open = false, x = 0
    r.scores.forEach((s, i) => { if (s < 0) { if (open) d += `L${x} 100Z`; open = false; return } x = Math.min(length, i * step); d += open ? `L${x} ${100 - s}` : `M${x} 100L${x} ${100 - s}`; open = true })
    return open ? d + `L${x} 100Z` : d
  }
  const go = (e: MouseEvent) => { const b = (e.currentTarget as HTMLElement).getBoundingClientRect(); seek(Math.max(0, Math.min(1, (e.clientX - b.left) / b.width)) * length) }
  async function choose(to: string[] | null) {
    if (busy) return
    busy = true; wrong = ''
    try { await api.patch('/me', { settings: { skip_to: to } }); if (app.me) (app.me.settings as Record<string, unknown>).skip_to = to; await read() } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  // Labels chosen on other scenes that this one doesn't have stay chosen.
  const flip = (label: string) => { const own = (app.me?.settings as Record<string, unknown> | undefined)?.skip_to, had = Array.isArray(own) ? (own as string[]) : (t?.rows ?? []).filter(r => r.skip_to).map(r => r.label); return choose(had.includes(label) ? had.filter(l => l !== label) : [...had, label]) }
</script>
{#if t && rows.length}
  <section class="tracks">
    <div class="mhead"><h2>In this video</h2><button class="do" aria-pressed={choosing} onclick={() => (choosing = !choosing)}>{choosing ? 'Done' : 'Skip to…'}</button></div>
    {#if choosing}<p class="hint2">The intro ends at the first of those chosen. This is your own choice, for every scene. <button class="lnk" disabled={busy} onclick={() => choose(null)}>Use {t.plugin}'s choice</button></p>{/if}
    <div class="tgrid" class:choosing>
      {#each shown as r (r.label)}
        {#if choosing}<label class="tname pick1"><input type="checkbox" checked={r.skip_to} disabled={busy} onchange={() => flip(r.label)} /><span>{name(r)}</span></label>
        {:else}<button class="tname" aria-label="Play {name(r)} at {time(r.first ?? r.blocks[0][0])}" onclick={() => seek(r.first ?? r.blocks[0][0])}><span>{name(r)}</span></button>{/if}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -- the name beside it does it with keys, as does the player's own line -->
        <div class="tlane" onclick={go}><svg viewBox="0 0 {length} 100" preserveAspectRatio="none" aria-hidden="true">{#if r.scores.length}<path d={shape(r, t.spacing)} />{/if}{#each r.blocks as [a, b] (a)}<rect x={a} width={b - a} height="100" />{/each}</svg></div>
      {/each}
      <i class="tnow" style="--at:{Math.min(1, at / (length || 1))}"></i>
    </div>
    {#if rows.length > FEW && !choosing}<button class="lnk" onclick={() => (all = !all)}>{all ? 'Fewer' : `All ${rows.length}`}</button>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </section>
{/if}
<style>
  .tgrid { --names: clamp(96px, 24%, 190px); position: relative; display: grid; grid-template-columns: var(--names) minmax(0, 1fr); gap: 4px 12px; align-items: center; margin-top: 8px; }
  .tname { display: flex; align-items: center; gap: 8px; min-width: 0; min-height: 32px; padding: 0; border: 0; background: none; color: inherit; font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
  .tname span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tname input { flex: none; width: 20px; height: 20px; accent-color: var(--accent); }
  .tlane { height: 24px; overflow: hidden; border-radius: calc(6px * var(--rs)); background: var(--bg2); cursor: pointer; }
  .tlane svg { display: block; width: 100%; height: 100%; }
  /* Icons everywhere else are drawn with lines; these are shapes. */
  path, rect { fill: var(--accent); stroke: none; } path { opacity: .3; } rect { opacity: .75; }
  .tnow { position: absolute; top: 0; bottom: 0; left: calc(var(--names) + 12px); width: calc(100% - var(--names) - 12px); transform: translateX(calc(var(--at) * 100%)); border-left: 2px solid var(--ink); pointer-events: none; }
  .tgrid { overflow: hidden; }
  .lnk { min-height: 32px; }
  @media (pointer: coarse) { .tname { min-height: 44px; } .tlane { height: 32px; } }
</style>
