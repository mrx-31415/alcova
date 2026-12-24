<script lang="ts">
  import { DEEPEST, parts, say, type Choice } from './lib/filter'
  import { app } from './lib/state.svelte'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import Self from './Group.svelte'
  /** A group of what is chosen, with those inside it. It can be folded to one line, changed and removed. */
  let { g, depth = 1 }: { g: Choice; depth?: number } = $props()
  const on = $derived(app.view.at === g.id), own = $derived(parts(g).filter(p => !p.group)), some = $derived(parts(g).length > 0)
  const change = (f: () => void) => { f(); app.changed() }
</script>
<div class="grp" data-edit="group:{g.id}" class:on class:not={g.not} role="group" aria-label={some ? `Group: ${g.not ? 'not ' : ''}${say(g)}` : 'Empty group'}>
  <div class="gtop">
    <button class="fold" aria-expanded={!g.folded} aria-label={g.folded ? 'Unfold the group' : 'Fold the group'} onclick={() => change(() => { g.folded = !g.folded })}><svg viewBox="0 0 24 24" class:up={!g.folded} aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
    {#if g.folded}<span class="gsum word">{g.not ? 'Not ' : ''}{some ? say(g) : 'empty'}</span>
    {:else}<select aria-label="How the group's parts go together" value={g.mode ?? 'all'} onchange={e => { const how = e.currentTarget.value; change(() => { g.mode = how === 'all' ? undefined : (how as 'any' | 'file') }) }}><option value="any">Any of</option><option value="all">All of</option><option value="file">One file with</option></select>
      <button class="turn" aria-pressed={!!g.not} title="Leave out what fits the group" onclick={() => change(() => { g.not = !g.not })}>Not</button>{/if}
    <span class="gap1"></span>
    {#if !on}<button class="small1" onclick={() => { g.folded = false; app.group(g.id) }}>Edit</button>{/if}
    <button class="gx" aria-label="Remove the group" onclick={() => app.dropGroup(g.id!)}><Icon name="close" /></button>
  </div>
  {#if !g.folded}
    {#if g.mode === 'file'}<small>One and the same file has to fit all of this, also one that isn’t the one that plays. Without such a group only the one that plays counts.</small>{/if}
    {#if own.length}<div class="chips"><Chips parts={own} /></div>{/if}
    {#each g.groups ?? [] as x (x.id)}<Self g={x} depth={depth + 1} />{/each}
    {#if !some}<small>{on ? 'Empty: choose filters below' : 'Empty, so it changes nothing'}</small>{/if}
    {#if on && depth < DEEPEST}<button class="addor" onclick={() => app.group()}>A group inside this one…</button>{/if}
  {/if}
</div>
<style>
  .grp { margin-top: 6px; padding: 6px 8px 8px; border: 1px solid var(--line); border-left: 3px solid var(--dim); border-radius: calc(10px * var(--rs)); }
  .grp.not { border-left-style: dashed; }
  .grp.on { border-color: var(--accent); background: var(--up); }
  .gtop { display: flex; align-items: center; gap: 4px; min-height: 36px; }
  .gtop button { flex: none; min-width: 34px; height: 34px; border-radius: calc(9px * var(--rs)); display: grid; place-items: center; }
  .gtop button:hover { background: var(--up); }
  .gtop svg, .gx :global(svg) { width: 17px; height: 17px; }
  .up { transform: rotate(180deg); }
  .gap1 { flex: 1; }
  .gsum { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; font-size: 14px; }
  .gtop select { flex: none; height: 34px; padding: 0 4px; border: 0; border-radius: calc(9px * var(--rs)); background: none; color: var(--ink); font-weight: 600; font-size: 14px; }
  .gtop .turn, .gtop .small1 { padding: 0 9px; font-weight: 600; font-size: 14px; color: var(--dim); }
  .gtop .turn[aria-pressed=true] { background: var(--ink); color: var(--bg); }
  .gtop .small1 { color: var(--accent); }
  small { display: block; padding: 2px 4px; }
  @media (pointer: coarse) { .gtop button, .gtop select { min-width: 42px; height: 42px; } .gtop select { font-size: 16px; } }
</style>
