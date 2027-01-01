<script lang="ts">
  import { KINDS, short, type Block } from './lib/flame'
  import { num } from './lib/format'
  /** A flame chart: wider took longer, and what is below was part of what is above. */
  let { blocks, label, of, press }: { blocks: Block[]; label: string; /** What the whole width is, in milliseconds */ of: number; press?: (b: Block) => void } = $props()
  const key = (b: Block) => b.depth + '\n' + b.path.join('\n'), rows = $derived(Math.max(...blocks.map(b => b.depth)) + 1)
  let at = $state('')
  const seen = $derived(blocks.find(b => key(b) === at) ?? blocks[0]), kinds = $derived([...new Set(blocks.map(b => b.kind))].filter(k => k !== 'of'))
  const share = (b: Block) => of ? `${(100 * b.ms / of).toFixed(b.ms / of < 0.1 ? 1 : 0)}%` : ''
</script>
<div class="flame">
  <div class="rows" role="group" aria-label={label} style:height="{rows * 30}px">{#each blocks as b (key(b))}<button class="k-{b.kind}" class:on={seen === b} class:thin={b.width <= 0.03} style:left="{b.left * 100}%" style:width="{b.width * 100}%" style:top="{b.depth * 30}px" aria-label="{b.name}, {short(b.ms)}"
    onpointerenter={e => { if (e.pointerType === 'mouse') at = key(b) }} onfocus={() => (at = key(b))} onclick={() => { at = key(b); press?.(b) }}>{b.width > 0.03 ? b.name : ''}</button>{/each}</div>
  <p class="says"><b>{short(seen.ms)}</b> {share(seen)}{#if seen.count}, {num(seen.count)} {seen.count === 1 ? 'time' : 'times'}{/if}{#if seen.kind !== 'of' && seen.name !== KINDS[seen.kind]}, {KINDS[seen.kind].toLowerCase()}{/if}<span>{seen.name}</span></p>
  <ul>{#each kinds as k (k)}<li><i class="k-{k}"></i>{KINDS[k]}</li>{/each}</ul>
</div>
<style>
  .rows { position: relative; }
  .rows button { position: absolute; height: 28px; padding: 0 6px; overflow: hidden; border-radius: calc(5px * var(--rs)); border-right: 1px solid var(--bg); background: color-mix(in srgb, var(--c) 34%, var(--bg2)); color: var(--ink); font-size: 12.5px; line-height: 28px; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  .rows .thin { padding: 0; border-right: 0; }
  .rows button.on { box-shadow: inset 0 0 0 1.5px var(--c); }
  .rows button:focus-visible { z-index: 1; outline-offset: -2px; }
  .k-of { --c: var(--dim); } .k-work { --c: var(--accent); } .k-database { --c: var(--accent2); } .k-plugin { --c: var(--accent3); } .k-frame { --c: var(--info); } .k-wait { --c: var(--bad); } .k-rest { --c: var(--dim); }
  .says { min-height: 62px; margin: 8px 0 0; color: var(--dim); font-size: 14px; } .says b { color: var(--ink); } .says span { display: block; color: var(--ink); overflow-wrap: anywhere; }
  ul { display: flex; flex-wrap: wrap; gap: 4px 16px; margin: 6px 0 0; padding: 0; list-style: none; color: var(--dim); font-size: 13.5px; } li { display: flex; align-items: center; gap: 6px; } li i { width: 12px; height: 12px; border-radius: 3px; background: var(--c); }
</style>
