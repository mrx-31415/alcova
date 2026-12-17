<script lang="ts">
  // Draws inputs that a plugin described. Every client can do this its own way.
  import type { Field, Values } from './plugins.svelte'
  let { fields, values = $bindable() }: { fields: Field[]; values: Values } = $props()
  const uid = $props.id()
</script>

{#each fields as f (f.key)}
  <div class="field" class:row={f.type === 'toggle'}>
    <label for="{uid}-{f.key}">{f.label}</label>
    {#if f.type === 'toggle'}<input id="{uid}-{f.key}" type="checkbox" role="switch" bind:checked={() => !!values[f.key], v => values[f.key] = v}>
    {:else if f.type === 'choice'}<select id="{uid}-{f.key}" bind:value={values[f.key]}>{#each f.options as o (o)}<option>{o}</option>{/each}</select>
    {:else if f.type === 'number' && f.max - f.min <= 100}<span class="range"><input id="{uid}-{f.key}" type="range" min={f.min} max={f.max} step={f.step} bind:value={values[f.key]}><output class="num">{values[f.key]}</output></span>
    {:else if f.type === 'number'}<input id="{uid}-{f.key}" type="number" min={f.min} max={f.max} step={f.step} bind:value={values[f.key]}>
    {:else}<input id="{uid}-{f.key}" type="text" maxlength="2000" bind:value={values[f.key]}>{/if}
    {#if f.help}<small class="dim">{f.help}</small>{/if}
  </div>
{/each}

<style>
  .field { display:grid; gap:4px; margin:12px 0 } .row { grid-template-columns:1fr auto; align-items:center } small { grid-column:1/-1 }
  .range { display:flex; gap:10px; align-items:center } .range input { flex:1; min-width:0; padding:0; accent-color:var(--accent) } output { min-width:3ch; text-align:right }
  input[type=checkbox] { width:22px; height:22px; min-height:0; accent-color:var(--accent) }
  @media (max-width:600px) { input,select { min-height:44px; font-size:16px } }
</style>
