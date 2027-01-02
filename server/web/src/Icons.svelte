<script lang="ts">
  import { iconOf, ICONS } from './lib/mood'
  import Icon from './Icon.svelte'
  /** The drawings a mood or a profile can have. */
  let { icon = $bindable(), says, none = 'mood' }: { icon: string | null; says: string; /** What is drawn without one */ none?: string } = $props()
</script>
<div class="set1 tall"><div><h3>Icon</h3><p>{says}</p></div><div class="icons" role="group" aria-label="Icon">{#each [[null, 'None of these'], ...Object.entries(ICONS)] as [i, label] (i)}<button type="button" aria-pressed={icon === i} aria-label={label} title={label} onclick={() => (icon = i)}><Icon name={i ? iconOf({ icon: i }) : none} /></button>{/each}</div></div>

<style>
  .icons { display: grid; grid-template-columns: repeat(auto-fill, minmax(44px, 1fr)); gap: 4px; width: 100%; } .icons button { display: grid; place-items: center; height: 44px; border-radius: calc(12px * var(--rs)); color: var(--dim); } .icons button:hover { background: var(--up); color: var(--ink); } .icons button[aria-pressed=true] { background: var(--accent); color: var(--on); } h3 { overflow-wrap: anywhere; }
</style>
