<script lang="ts">
  /** Another drawing of a backdrop with depth, and its settings. For the page as this person has it, and for a theme being made. */
  import { slide } from 'svelte/transition'
  import Backdrop from './Backdrop.svelte'
  import { PAINTED } from './lib/paintings'
  import { KNOBS, RANGES, full, type Numbered, type Tune } from './lib/tune'
  let { kind, tune, set }: { kind: string; tune: Tune; set: (t: Tune) => void } = $props()
  const id = $props.id(), knobs = $derived(KNOBS[kind]), now = $derived(full(kind, tune)), changed = $derived(Object.values(tune).some(x => x !== undefined))
  const painted = $derived(PAINTED.includes(kind))
  let open = $state(false), more = $state(false)
  /** Four at a time, next to ours: those the one in use belongs to, until shuffled. */
  const MANY = 4
  let from = $derived(now.draw ? now.draw - ((now.draw - 1) % MANY) : 1)
  const shuffle = () => { const first = Math.floor(Math.random() * Math.floor(RANGES.draw[1] / MANY)) * MANY + 1; change({ draw: first }) }
  const change = (t: Tune) => set({ ...tune, ...t })
  // The small ones follow a slider once it rests: seven drawings for each step would make it stick.
  let settled = $state<Tune>({})
  $effect(() => { const t = { amount: now.amount, shape: now.shape, colour: now.colour, mirrored: now.mirrored }, wait = setTimeout(() => (settled = t), 150); return () => clearTimeout(wait) })
  const still = matchMedia('(prefers-reduced-motion:reduce)').matches
</script>
{#snippet slider(key: Numbered, name: string, range: readonly [number, number], percent = true)}<label class="fld"><span>{name}<output>{now[key]}{percent ? '%' : ''}</output></span><input type="range" aria-label={name} min={range[0]} max={range[1]} step={percent ? 5 : 1} value={now[key]} oninput={e => change({ [key]: +e.currentTarget.value })} /></label>{/snippet}
{#snippet always()}{@render slider('strength', 'Strength', RANGES.strength)}{@render slider('movement', 'Movement', RANGES.movement)}{/snippet}
{#snippet over()}<button class="do" aria-pressed={now.mirrored} onclick={() => change({ mirrored: !now.mirrored })}>Mirrored</button>{/snippet}
{#if knobs || painted}<div class="adjust">
  <button class="do" aria-expanded={open} aria-controls={id} onclick={() => (open = !open)}>Adjust</button>
  {#if open}<div {id} role="group" aria-label="Adjust the backdrop" transition:slide={{ duration: still ? 0 : 160 }}>
    {#if knobs}<div class="draws"><button class="do main" onclick={shuffle}>Shuffle</button>
      {#each [0, ...Array.from({ length: MANY }, (_, i) => from + i)] as draw (draw)}<button class="draw1" aria-label={draw ? `Drawing ${draw}` : 'The original'} title={draw ? `Drawing ${draw}` : 'The original'} aria-pressed={now.draw === draw} onclick={() => change({ draw })}><Backdrop {kind} tune={{ ...settled, draw }} small /></button>{/each}</div>
    <div class="trow">{@render slider('amount', knobs.amount.name, knobs.amount.range, false)}{@render slider('shape', knobs.shape.name, knobs.shape.range)}</div>
    {#if more}<div class="trow">{@render always()}
      <label class="fld"><span>Colours</span><select value={now.colour} onchange={e => change({ colour: +e.currentTarget.value })}><option value={1}>Main colour first</option><option value={2}>Second colour first</option><option value={3}>Third colour first</option></select></label></div>{/if}{:else}<div class="trow">{@render always()}</div>{/if}
    <div class="tmine">{#if knobs}<button class="do" aria-expanded={more} onclick={() => (more = !more)}>{more ? 'Less' : 'More'}</button>{/if}{#if more || painted}{@render over()}{/if}<button class="do" disabled={!changed} onclick={() => set({})}>Start over</button></div>
  </div>{/if}
</div>{/if}
<style>
  .adjust { margin-top: 12px; }
  .adjust > div { display: grid; gap: 12px; padding-top: 12px; }
  .draws { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 8px; }
  .draws .do { height: 100%; min-height: 52px; padding: 0 8px; }
  .draw1 { min-height: 52px; border-radius: min(calc(8px * var(--rs)), 11px); }
  .draw1[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--accent); }
  .fld > span { display: flex; justify-content: space-between; }
  .tmine .do[aria-pressed='true'] { box-shadow: inset 0 0 0 2px var(--accent); }
</style>
