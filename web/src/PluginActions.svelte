<script lang="ts">
  import { api } from './api'
  import Fields from './Fields.svelte'
  import { defaults, plugins, type Answer, type Values } from './plugins.svelte'
  let { scene, done }: { scene: number; done: () => void } = $props()
  let busy = $state(''), answer = $state.raw<Answer & { path: string }>(), values = $state<Values>({})
  const all = $derived(plugins.list.filter(p => p.enabled).flatMap(p => p.manifest.actions.map(a => ({ ...a, by: p.manifest.name, path: `/plugins/${p.id}/actions/${a.id}` }))))
  async function run(path: string, form?: Values) {
    busy = path
    try {
      const r = await api<Answer>(path, { scene, form: form ?? null })
      answer = { ...r, path }; values = defaults(r.form)
      if (!r.form.length) done()
    } catch (e) { answer = { message: (e as Error).message, tone: 'bad', form: [], path } } finally { busy = '' }
  }
</script>

{#if all.length}<div class="row">{#each all as a (a.path)}<button title={a.by} disabled={!!busy} onclick={() => run(a.path)}>{busy === a.path ? 'Working…' : a.label}</button>{/each}</div>{/if}
{#if answer}
  <div class="answer {answer.tone}" role="status">{answer.message}
    {#if answer.form.length}{@const a = answer}<form onsubmit={e => { e.preventDefault(); run(a.path, $state.snapshot(values)) }}><Fields fields={a.form} bind:values /><button class="on" disabled={!!busy}>Save</button> <button type="button" onclick={() => answer = undefined}>Cancel</button></form>{/if}</div>
{/if}

<style>
  .row { display:flex; flex-wrap:wrap; gap:6px; margin:10px 0 } .answer { margin:10px 0; padding:10px 12px; border:1px solid var(--line); border-left:3px solid var(--dim); border-radius:6px; max-width:480px; overflow-wrap:anywhere }
  .good { border-left-color:var(--good) } .bad { border-left-color:var(--bad) } .accent { border-left-color:var(--accent) }
</style>
