<script lang="ts">
  import { alwaysAny, DEEPEST, joined, parts, plain, say, type Choice, type Joined, type Kind } from './lib/filter'
  import { app } from './lib/state.svelte'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import Self from './Group.svelte'
  /** A group of what is chosen, with those inside it. It can be folded to one line, changed and removed. */
  let { g, depth = 1 }: { g: Choice; depth?: number } = $props()
  const on = $derived(app.view.at === g.id), own = $derived(parts(g).filter(p => !p.group)), some = $derived(parts(g).length > 0), any = $derived(g.mode === 'any')
  /** Choices with "or" between them, in line with the others. It is a box if it says more, or someone wants it to. */
  let more = $state(false)
  $effect(() => { if (!on) more = false })
  const simple = $derived(depth === 1 && plain(g) && !g.folded && !more)
  /** What pressing a word in the line does. A scene has one studio, so "each has to fit" says nothing for a list of those. */
  function turn(j: Joined) {
    if (app.grouping) return
    if (j.by === 'and') return () => app.loosen(g)
    const kinds = new Set(j.all.map(x => ('all' in x || x.not ? '' : x.key.split(':')[0])))
    return kinds.size === 1 && alwaysAny([...kinds][0] as Kind) ? undefined : () => app.each(g)
  }
  const change = (f: () => void) => { f(); app.changed() }
</script>
{#snippet slot()}<span class="next1"><small class="by">{any ? 'or' : 'and'}</small><span>choose below</span></span>{/snippet}
{#if simple}
<div class="grp simple" class:on data-edit="group:{g.id}" role="group" aria-label={`Group: ${say(g)}`}><Chips joined={joined(g)} {turn} />{#if !app.grouping}<button class="orin" aria-label="Add one that is enough as well" onclick={() => app.group(g.id)}><Icon name="plus" />or…</button>{:else if on}{@render slot()}<button class="orin" onclick={() => (more = true)}>More ways…</button>{/if}</div>
{:else}
<div class="grp" data-edit="group:{g.id}" class:on class:not={g.not} role="group" aria-label={some ? `Group: ${g.not ? 'not ' : ''}${say(g)}` : 'Empty group'}>
  <div class="gtop">
    <button class="fold" aria-expanded={!g.folded} aria-label={g.folded ? 'Unfold the group' : 'Fold the group'} onclick={() => change(() => { g.folded = !g.folded })}><svg viewBox="0 0 24 24" class:up={!g.folded} aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
    {#if g.folded}<span class="gsum word">{#if g.not}<b class="out">Not</b>{' '}{/if}{some ? say(g) : 'empty'}</span>
    {:else}<span class="gsay" class:out={g.not}>{g.not ? (any ? 'None of these' : 'Not all of these') : any ? 'Any of these' : 'All of these'}</span>{/if}
    {#if !on}<button class="small1" onclick={() => { g.folded = false; app.group(g.id) }}>Edit</button>{/if}
    <button class="gx" aria-label="Remove the group" onclick={() => app.dropGroup(g.id!)}><Icon name="close" /></button>
  </div>
  {#if !g.folded}
    <div class="gways">
      <button class="turn" aria-pressed={!!g.not} title="Leave out what fits the group" onclick={() => change(() => { g.not = !g.not || undefined })}><Icon name="minus" />Not</button>
      <div class="seg" role="group" aria-label="How the group's parts go together"><button aria-pressed={any} onclick={() => change(() => { g.mode = 'any' })}>Any of</button><button aria-pressed={!any} onclick={() => change(() => { g.mode = undefined })}>All of</button></div>
    </div>
    {#if own.length}<div class="chips"><Chips joined={joined(g)} /></div>{/if}
    {#each g.groups ?? [] as x, i (x.id)}{#if i || own.length}<small class="by">{any ? 'or' : 'and'}</small>{/if}<Self g={x} depth={depth + 1} />{/each}
    {#if on && some}{@render slot()}{/if}
    {#if !some}<small>{on ? 'Empty: choose filters below' : 'Empty, so it changes nothing'}</small>{/if}
    {#if on && depth < DEEPEST}<button class="addor" onclick={() => app.group()}>A group inside this one…</button>{/if}
  {/if}
</div>
{/if}
<style>
  .grp { margin-top: 6px; padding: 6px 8px 8px; border: 1px solid var(--line); border-left: 3px solid var(--dim); border-radius: calc(10px * var(--rs)); }
  .grp.simple { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; max-width: 100%; margin: -4px 0; padding: 4px; border: 0; border-radius: calc(11px * var(--rs)); box-shadow: inset 0 0 0 1.5px var(--line); } .grp.simple.on { box-shadow: inset 0 0 0 1.5px var(--accent); }
  .orin { position: relative; display: flex; align-items: center; gap: 3px; min-height: 32px; padding: 0 10px 0 7px; border-radius: calc(8px * var(--rs)); color: var(--accent); font-weight: 600; font-size: 13.5px; } .orin:hover { background: var(--up); } .orin :global(svg) { width: 15px; height: 15px; }
  /* Where the next choice goes. */
  .next1 { display: flex; align-items: center; gap: 6px; } .grp:not(.simple) > .next1 { margin-top: 6px; } .next1 .by { padding: 0; font-weight: 600; color: var(--dim); } .next1 span { padding: 5px 12px; border: 1.5px dashed var(--accent); border-radius: calc(8px * var(--rs)); color: var(--dim); font-size: 13.5px; }
  .grp.on { border-color: var(--accent); background: var(--up); }
  .grp.not { border-left-color: var(--bad); }
  .gtop { display: flex; align-items: center; gap: 4px; min-height: 36px; }
  .gtop button { flex: none; min-width: 34px; height: 34px; border-radius: calc(9px * var(--rs)); display: grid; place-items: center; }
  .gtop button:hover { background: var(--up); }
  .gtop svg, .gx :global(svg) { width: 17px; height: 17px; }
  .up { transform: rotate(180deg); }
  .gsum, .gsay { flex: 1; min-width: 0; }
  .gsay { font-weight: 600; font-size: 14px; line-height: 1.25; }
  .out { color: var(--bad); }
  .gsum { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; font-size: 14px; }
  .gtop .small1 { padding: 0 9px; font-weight: 600; font-size: 14px; color: var(--accent); }
  .gways { display: flex; gap: 8px; margin: 2px 0 8px; }
  .gways .seg { flex: 1; }
  .gways .seg button { height: 32px; }
  .turn { flex: none; display: flex; align-items: center; gap: 5px; height: 38px; padding: 0 12px 0 9px; border-radius: calc(12px * var(--rs)); box-shadow: inset 0 0 0 1.5px var(--line); color: var(--dim); font-weight: 600; font-size: 14px; }
  .turn :global(svg) { width: 15px; height: 15px; stroke-width: 2.6; }
  .turn[aria-pressed=true] { background: var(--bad); color: var(--bg); box-shadow: none; }
  .grp.on .seg { background: var(--bg2); }
  .grp > .by { margin: 6px 0 -2px; font-weight: 600; font-size: 13px; }
  small { display: block; padding: 2px 4px; }
  @media (pointer: coarse) { .gtop button { min-width: 42px; height: 42px; } .gways .seg button { height: 38px; } .turn { height: 44px; } }
</style>
