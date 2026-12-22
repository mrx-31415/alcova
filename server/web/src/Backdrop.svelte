<script lang="ts">
  /** What is drawn behind the page, or a small piece of it for the chooser. */
  import { DRAWN, FIELD, stars } from './lib/backdrop'
  let { kind, small = false }: { kind: string; small?: boolean } = $props()
  const shapes = $derived(DRAWN[kind]?.() ?? []), sky = $derived(kind === 'stars' ? stars() : null)
</script>
<div class="behind" class:small data-kind={kind} aria-hidden="true">
  {#if shapes.length || sky}<svg viewBox={small ? (kind === 'facets' || kind === 'stars' ? '150 150 620 330' : '500 0 1100 600') : `0 0 ${FIELD.w} ${FIELD.h}`} preserveAspectRatio="xMidYMid slice">
    {#each shapes as s, i (i)}<path d={s.d} style:fill={s.line ? 'none' : s.fill} style:stroke={s.line || kind === 'facets' ? s.fill : 'none'} style:stroke-width={s.line && (small ? s.line * 2 : s.line)} style:opacity={s.see} />{/each}
    {#if sky}{#each sky.lines as l (l.d)}<path class="ray" d={l.d} style:opacity={l.near} />{/each}{#each sky.dots as d, i (i)}<circle cx={d.x} cy={d.y} r={small ? d.r * 2 : d.r} />{/each}{/if}
  </svg>{/if}
</div>
