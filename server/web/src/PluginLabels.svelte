<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { app } from './lib/state.svelte'
  import { load } from './lib/tags.svelte'
  import TagPick from './TagPick.svelte'
  /** The plugin's own words for what it finds, and the tag each one adds. Only words it has used so far are known. */
  let { id }: { id: string } = $props()
  let all = $state<Schemas['Label'][]>([]), open = $state(''), wrong = $state('')
  const at = `/plugins/${untrack(() => id)}/labels`
  $effect(() => { Promise.all([api.get<Schemas['Label'][]>(at), load()]).then(([l]) => (all = l), e => (wrong = (e as Error).message)) })
  async function put(label: string, tag: number | null) { wrong = ''; try { all = await api.put<Schemas['Label'][]>(at, { [label]: tag }); open = '' } catch (e) { wrong = (e as Error).message } }
</script>
{#if all.length || wrong}<details class="whobox" id="s-{id}..words" open={app.path[2] === id + '..words'}><summary>What its words mean<small class="n1">{all.length}</small></summary><p>A moment gets the tag beside the word. Without one, the word becomes its title.</p><div class="lines">
  {#each all as l (l.label)}<div class="wrap1"><span><b>{l.label}</b>{#if l.tag?.name !== l.label}<small>{l.tag ? `Tag: ${l.tag.name}` : 'No tag'}</small>{/if}</span>
    {#if open === l.label}<TagPick label="Tag for {l.label}" pick={t => put(l.label, t)} />{#if l.tag}<button class="do" onclick={() => put(l.label, null)}>No tag</button>{/if}<button class="do" onclick={() => (open = '')}>Cancel</button>
    {:else}<button class="do" aria-label="Change the tag for {l.label}" onclick={() => (open = l.label)}>Change</button>{/if}</div>{/each}
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}</div></details>{/if}
<style>
  p { margin: 0 0 8px; color: var(--dim); font-size: 14px; }
  .n1 { margin-left: 8px; color: var(--dim); font-weight: 450; }
</style>
