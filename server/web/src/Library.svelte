<script lang="ts">
  import { app } from './lib/state.svelte'
  import Changes from './Changes.svelte'
  import Health from './Health.svelte'
  import New from './New.svelte'
  import Tabs from './Tabs.svelte'
  /** Looking after the library: what is new, what may need work, and what was changed. Each tab keeps an address of its own. */
  const tabs = $derived([{ key: 'new', name: 'New scenes', n: app.fresh }, { key: 'health', name: 'Health' }, { key: 'changes', name: 'Changes' }])
</script>
<div class="head"><h1>Library</h1>{#if app.page === 'new' && app.me?.administrator}<a class="do tolib" href="#/settings/libraries">Look for new files</a>{/if}</div>
{#if app.me?.can_edit}<Tabs {tabs} at={app.page} go={k => (location.hash = '#/' + k)} label="Library" />{/if}
<div class="lpart" id="part-{app.page}" role={app.me?.can_edit ? 'tabpanel' : undefined} aria-labelledby={app.me?.can_edit ? `tab-${app.page}` : undefined}>
  {#if app.page === 'new'}<New />{:else if app.page === 'changes'}<Changes />{:else}<Health />{/if}
</div>
<style>
  .lpart { padding-top: 18px; }
  .lpart :global(.newp) { margin-inline: 0; }
</style>
