<script lang="ts">
  import { covers } from './lib/covers'
  import Icon from './Icon.svelte'
  /** Practice for when Alcova isn't certain, with made-up films. Nothing here is saved. */
  let { shown = $bindable(0), said = $bindable('') }: { /** Which of the matches */ shown?: number; said?: '' | 'yes' | 'no' } = $props()
  const FILMS = [
    { cover: 'train', title: 'The night train', facts: 'Lumen · 20:44 · Ada Moss', why: 'As long as yours, but only part of the name fits', right: true },
    { cover: 'surfer', title: 'Last train to the coast', facts: 'Skyline Films · 12:40 · Kit Rowe', why: '8 minutes shorter than yours', right: false },
  ]
  const f = $derived(FILMS[shown])
  let yes = $state<HTMLElement>()
  $effect(() => { if (said === 'yes') yes?.focus({ preventScroll: true }) })
</script>
{#snippet film(cover: string, title: string, facts: string, why = '', right = false)}<div class="film"><i style="background-image:url({covers[cover]})"></i><div><b>{title}</b><small>{facts}</small>{#if why}<small class="why" class:right><Icon name={right ? 'check' : 'close'} />{why}</small>{/if}</div></div>{/snippet}
<div class="sets one1"><p class="lab">Your file</p>{@render film('train', 'night_train_final2.mp4', '20:44')}</div>
{#if said === 'yes'}<div class="sets one1 good1" role="status" tabindex="-1" bind:this={yes}><h3><Icon name="check" />That's it</h3>{@render film(f.cover, f.title, f.facts)}<p>Title, studio and performer are filled in. If you picked the wrong one, <b>Undo</b> takes it all back.</p></div>
{:else}<div class="sets one1" role="group" aria-label="Is it this one?"><p class="lab">Is it this one? Match {shown + 1} of {FILMS.length}</p>{#key shown}{@render film(f.cover, f.title, f.facts, f.why, f.right)}{/key}
  <div class="acts"><button class="do" class:main={f.right} onclick={() => (said = f.right ? 'yes' : 'no')}>Yes, use it</button><button class="do" onclick={() => { shown = 1 - shown; said = '' }}>Show the other match</button></div>
  {#if said === 'no'}<p class="hint1" role="status">Look again: this one is 8 minutes shorter, and the picture is a different one.</p>{/if}</div>{/if}
<style>
  .one1 { display: grid; gap: 10px; padding-block: 14px; box-shadow: inset 0 0 0 1px var(--line); outline: 0; } .good1 { box-shadow: inset 0 0 0 2px var(--accent); }
  .lab { margin: 0; color: var(--dim); font-size: 13.5px; font-weight: 600; } p { margin: 0; } h3 { display: flex; align-items: center; gap: 7px; margin: 0; } h3 :global(svg) { width: 19px; height: 19px; color: var(--good); }
  .film { display: grid; grid-template-columns: 128px 1fr; gap: 14px; align-items: center; } .film i { aspect-ratio: 16/9; border-radius: calc(var(--r) * .7); background: var(--up) center/cover; } .film > div { min-width: 0; display: grid; gap: 3px; } .film b { overflow-wrap: anywhere; } .film small { color: var(--dim); font-size: 14px; }
  .why { display: flex; align-items: center; gap: 5px; } .film .why { color: var(--warn); } .film .why.right { color: var(--good); } .why :global(svg) { flex: none; width: 15px; height: 15px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; } .hint1 { color: var(--warn); }
  @media (max-width: 480px) { .film { grid-template-columns: 104px 1fr; gap: 12px; } }
</style>
