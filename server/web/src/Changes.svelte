<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ago, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Run from './Run.svelte'
  /** What runs did to scenes, newest first: each opens on its own page of results. */
  let runs = $state<Schemas['RunInfo'][] | null>(null), wrong = $state('')
  const id = $derived(+(app.path[1] ?? 0))
  $effect(() => { if (!id) api.get<Schemas['RunInfo'][]>('/runs').then(r => (runs = r)).catch(e => (wrong = e.message)) })
  const parts = (n: Schemas['Counts']) => [[n.changed, 'changed'], [n.suggested, 'with suggestions'], [n.nothing, 'nothing found'], [n.undone, 'undone']].filter(([k]) => k).map(([k, t]) => `${num(k as number)} ${t}`).join(' · ')
</script>
{#if id}<Run {id} />
{:else}
  <div class="head"><h1>Changes</h1></div>
  <p class="hint2 chint">What was filled in, looked up or edited. Each can be undone, all of it or scene by scene.</p>
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  {#if runs}<div class="chl">{#each runs as r (r.id)}<a class="chr" href="#/changes/{r.id}"><span><b>{r.name}</b><small>{ago(r.at)}{r.by ? ` · ${r.by}` : ''}</small></span><small class="chn">{r.undone ? 'Undone' : parts(r.counts)}</small></a>{:else}<p class="mock">Nothing has been changed yet.</p>{/each}</div>{/if}
{/if}
