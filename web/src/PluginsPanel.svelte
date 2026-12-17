<script lang="ts">
  import { api } from './api'
  import Fields from './Fields.svelte'
  import { plugins, type Plugin, type Values } from './plugins.svelte'
  let { close }: { close: () => void } = $props()
  let error = $state(''), editing = $state(''), values = $state<Values>({}), saved = $state('')
  const send = (path: string, body: unknown) => api(path, body).then(() => { error = ''; plugins.load(); return true }, e => { error = e.message; return false })
  function edit(p: Plugin) { editing = editing === p.id ? '' : p.id; values = { ...p.settings }; saved = '' }
  async function save(p: Plugin) { if (await send('/plugins/' + p.id, { settings: $state.snapshot(values) })) saved = p.id }
  const makers = $derived(plugins.list.filter(p => p.manifest.covers && p.enabled))
</script>

<aside aria-label="Plugins">
  <header><h1>Plugins</h1><button class="plain" aria-label="Close plugins" onclick={close}>×</button></header>
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  <label class="slot"><span>Covers made by</span>
    <select value={plugins.covers ?? ''} onchange={e => send('/slots/covers', e.currentTarget.value || null)}><option value="">Built in</option>{#each makers as p (p.id)}<option value={p.id}>{p.manifest.name}</option>{/each}</select></label>
  {#each plugins.list as p (p.id)}
    <section>
      <div class="head"><b>{p.manifest.name}</b><input type="checkbox" role="switch" aria-label="Use {p.manifest.name}" checked={p.enabled} onchange={e => send('/plugins/' + p.id, { enabled: e.currentTarget.checked })}></div>
      <div class="dim">{p.manifest.description}</div>
      {#if p.enabled && p.trouble}<div class="bad">{p.running ? 'Running again. Last problem: ' : 'Not running: '}{p.trouble}{#if p.restarts > 1} ({p.restarts} restarts){/if}</div>{/if}
      {#if p.manifest.settings.length}<button class="plain" aria-expanded={editing === p.id} onclick={() => edit(p)}>Settings</button>{/if}
      {#if editing === p.id}<form onsubmit={e => { e.preventDefault(); save(p) }}><Fields fields={p.manifest.settings} bind:values /><button class="on">Save</button>{#if saved === p.id}<span class="dim" role="status">&nbsp;Saved</span>{/if}</form>{/if}
    </section>
  {:else}<p class="dim">No plugins installed.</p>{/each}
</aside>

<style>
  aside { width:min(380px,100vw); height:100%; overflow:auto; background:var(--panel); border-left:1px solid var(--line); padding:12px 16px }
  header,.head,.slot { display:flex; gap:10px; align-items:center } h1 { font-size:16px; margin:0; flex:1 } .head b,.slot span { flex:1 } .slot { padding:10px 0 }
  section { padding:12px 0; border-top:1px solid var(--line); overflow-wrap:anywhere } section > button { margin-left:-10px } .bad { color:var(--bad) } [role=switch] { width:22px; height:22px; min-height:0; accent-color:var(--accent) }
</style>
