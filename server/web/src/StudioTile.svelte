<script lang="ts">
  import type { Schemas } from './lib/api'
  import { num } from './lib/format'
  import Picture from './Picture.svelte'
  /** A studio as a card: up to three of its newest stills, its name and a line about it. */
  let { s, line = '' }: { s: Schemas['StudioCard']; line?: string } = $props()
  const n = $derived(Math.min(s.covers.length, 3))
</script>
<a class="stl-card" href="#/studio/{s.id}">
  <span class="stl-pics" data-n={n}>{#each s.covers.slice(0, 3) as h, i (i)}<span><Picture hash={h} sizes="(max-width:760px) 50vw, 320px" /></span>{/each}</span>
  <b>{s.name}</b>
  <small>{[`${num(s.scenes)} ${s.scenes === 1 ? 'scene' : 'scenes'}`, line].filter(Boolean).join(' · ')}</small>
</a>
<style>
  .stl-card { display: grid; gap: 3px; min-width: 0; }
  .stl-card b { margin-top: 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .stl-card small { color: var(--dim); }
  .stl-card:hover b { color: var(--accent); }
  /* One still fills it; with three, one large and two stacked. Pictures are cropped, never squashed. */
  .stl-pics { display: grid; aspect-ratio: 16 / 9; gap: 3px; border-radius: calc(14px * var(--rs)); overflow: hidden; background: var(--up); }
  .stl-pics[data-n='2'] { grid-template-columns: 1fr 1fr; }
  .stl-pics[data-n='3'] { grid-template-columns: 2fr 1fr; grid-template-rows: 1fr 1fr; }
  .stl-pics[data-n='3'] > span:first-child { grid-row: span 2; }
  .stl-pics > span { min-width: 0; min-height: 0; overflow: hidden; }
  .stl-pics :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
</style>
