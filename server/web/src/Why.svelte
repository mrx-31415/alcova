<script lang="ts">
  import { parts, switchedOff, type Choice } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import type { Trouble } from './lib/trouble'
  /** The whole filter as a list, where each part can be switched off for a moment to see what changes. Nothing here is saved. */
  let { total, trouble }: { total: number | null; trouble: Trouble | null } = $props()
  const sets = $derived(app.view.sets.filter(s => parts(s).length)), off = $derived(sets.reduce((n, s) => n + switchedOff(s).length, 0))
  const what = $derived(app.page === 'moments' ? ['moment', 'moments'] : ['scene', 'scenes'])
</script>
{#snippet list(s: Choice, dim: boolean)}
  <div class="wl" role="list">{#each parts(s) as p, i (p.key)}
    <div role="listitem" class:off={p.off || dim}>
      <label class="tick"><input type="checkbox" checked={!p.off} onchange={() => { p.turn!(); app.changed() }} aria-label={`${p.not ? 'Not ' : ''}${p.text}`} /><span class="word">{#if i}<small>{s.mode === 'any' ? 'or' : 'and'}</small>{/if} {#if p.not}<b>not</b> {/if}{p.group ? (p.group.mode === 'any' ? 'any of' : 'all of') : p.text}</span></label>
      {#if p.wrong && !p.off}<p class="back1">{p.wrong}</p>{/if}
      {#if p.group}{@render list(p.group, dim || !!p.off)}{/if}
    </div>{/each}</div>
{/snippet}
<div class="why" role="region" aria-label="What each part does">
  <div class="whead"><h4>Switch parts off</h4><button class="addor" onclick={() => app.explain(false)}>Done</button></div>
  <p class="wsay" class:bad={trouble} role="status">{#if trouble}{trouble.wrong ? 'The server can’t use this filter' : 'The server couldn’t be asked'}: {trouble.text}{:else if total == null}Counting…{:else if total}{num(total)} {what[total === 1 ? 0 : 1]} fit{total === 1 ? 's' : ''}{off ? `, with ${off === 1 ? 'one part' : off + ' parts'} off` : ''}{:else}Nothing fits{off ? `, also with ${off === 1 ? 'one part' : off + ' parts'} off` : ''}{/if}</p>
  {#each sets as s, i (s)}{#if i}<small class="or1">or else</small>{/if}{@render list(s, false)}{/each}
  {#if app.view.q}<p class="hint2">The search counts too: “<span class="word">{app.view.q}</span>”.</p>{/if}
  <p class="hint2">Only for looking: Done switches everything on again, and a saved filter stays as it is.</p>
</div>
<style>
  .why { margin: 10px 0; padding: 8px 12px 10px; border: 1px solid var(--accent); border-radius: calc(12px * var(--rs)); }
  .whead { display: flex; align-items: center; justify-content: space-between; } .whead h4 { margin: 0; }
  .wsay { margin-bottom: 4px; font-weight: 600; } .bad, .back1 { color: var(--bad); }
  .wl .wl { margin-left: 9px; padding-left: 16px; border-left: 2px solid var(--line); }
  .tick { min-height: 36px; padding: 0; } .word { overflow-wrap: anywhere; }
  .off > .tick .word { text-decoration: line-through; color: var(--dim); }
  .back1 { margin: 0 0 4px 30px; font-size: 13.5px; } .or1 { display: block; margin-top: 6px; font-weight: 600; }
  small { color: var(--dim); } .hint2 { margin-top: 6px; }
  @media (pointer: coarse) { .tick { min-height: 44px; } }
</style>
