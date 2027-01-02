<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { filterOf, says } from './lib/mood'
  import { moods } from './lib/moods.svelte'
  import { app } from './lib/state.svelte'
  /** While the filters are used to change a mood: what it leaves, and the way back. Also says where a mood doesn't count. */
  const panel = $derived(moods.panel), filter = $derived(panel && says(app.scenes) ? filterOf(app.scenes) : null)
  let count = $state<number | null>(null), turn = 0
  $effect(() => {
    const body = filter && JSON.stringify({ filter, guesses: panel!.draft.guesses }), me = ++turn
    if (!body) { count = null; return }
    const t = setTimeout(() => api.post<Schemas['MoodCount']>('/me/moods/count', JSON.parse(body)).then(r => { if (me === turn) count = r.scenes }, () => { if (me === turn) count = null }), 120)
    return () => clearTimeout(t)
  })
  /** Pages that look after the library: what a mood leaves out must not look unused there. */
  const whole = $derived(['health', 'new', 'changes'].includes(app.page) || (app.page === 'tags' && app.path[1] === 'tidy')), totals = $derived(app.page === 'page')
</script>
{#if panel}<div class="strip moodbar" role="region" aria-label={panel.draft.profile ? 'Changing a profile' : 'Changing a mood'}><div><b class="word">{panel.draft.name.trim() || (panel.draft.profile ? 'New profile' : 'New mood')}</b><p role="status">{#if !filter}Choose what it shows with the filters{:else if count != null}Leaves {num(count)} {count === 1 ? 'scene' : 'scenes'}{/if}</p></div><span><button class="do" onclick={() => moods.close(false)}>Cancel</button><button class="do main" disabled={!filter} onclick={() => moods.close(true)}>Use this filter</button></span></div>
{:else if moods.now && (whole || totals)}<p class="mock moodnote">{whole ? 'This page shows the whole library, whatever mood is on.' : 'Totals on this page can count the whole library, whatever mood is on.'}</p>{/if}

<style>
  /* A panel with the focus in it is lifted by making it relative, which would move this one away from the finger. */
  .moodbar { position: sticky !important; display: flex; top: 82px; z-index: 12; flex-wrap: wrap; margin-bottom: 24px; padding: 12px 14px; background: var(--bg2); box-shadow: inset 0 0 0 1.5px var(--accent); } .moodbar div { flex: 1 1 180px; min-width: 0; } b { overflow-wrap: anywhere; } p { margin: 0; color: var(--dim); min-height: 22px; }
  .moodbar span { display: flex; flex: none; gap: 8px; margin-left: auto; } .main { background: var(--accent); color: var(--on); } .moodnote { margin: 0 0 14px; }
</style>
