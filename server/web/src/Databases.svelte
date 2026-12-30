<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { together } from './lib/format'
  import Icon from './Icon.svelte'
  import Match from './Match.svelte'
  /** Which databases know a scene, and asking those that don't. */
  let { id, length, known, unknown, changed }: { id: number; /** Of its file */ length?: number | null; known: Schemas['Service'][]; unknown: string[]; changed: () => void } = $props()
  let looked = $state<Schemas['Looked'] | null>(null), busy = $state(false), wrong = $state(''), words = $state('')
  const said = (name: string) => looked?.services.find(v => v.name === name)?.state
  const SAYS: Record<string, string> = { found: 'Suggestions below', nothing: 'No match' }
  async function go(f: () => Promise<Schemas['Looked'] | null>) {
    busy = true; wrong = ''
    try { looked = await f(); changed() } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  const ask = (w?: string) => go(() => api.post<Schemas['Looked']>(`/scenes/${id}/look-up`, w ? { words: w } : {}))
  const use = (m: number, people: Record<string, string>) => go(() => api.post<Schemas['Looked']>(`/scenes/${id}/use`, { match: m, people }))
  // What was suggested stays only until the scene is looked up again; here it is just put away.
  const none = () => { if (looked) looked = { ...looked, matches: [], services: looked.services.map(v => (v.state === 'found' ? { ...v, state: 'nothing' } : v)) } }
  const undo = (run: number) => go(async () => { await api.post(`/runs/${run}/undo`, { scenes: [id] }); return null })
</script>
{#if known.length || unknown.length}<section class="dbs"><h2>Databases <span class="n">{known.length} of {known.length + unknown.length}</span></h2>
  <div class="dbgrid">
    {#each known as v (v.service + v.id)}{@const now = said(v.name) === 'used'}
      <svelte:element this={v.page ? 'a' : 'div'} class="db on" href={v.page} target={v.page ? '_blank' : undefined} rel={v.page ? 'noreferrer noopener' : undefined} title={v.id}>
        <span class="mark"><Icon name="check" /></span><span><b>{v.name}</b><small>{now ? 'Linked just now' : 'Linked'}</small></span>{#if v.page}<Icon name="out" />{/if}
      </svelte:element>{/each}
    {#each unknown as n (n)}{@const st = said(n)}
      <div class="db off {st ?? ''}"><span class="mark">{#if st === 'found'}?{:else if st === 'nothing'}<Icon name="minus" />{/if}</span><span><b>{n}</b><small>{busy && !st ? 'Asking…' : st ? SAYS[st] : 'Not linked'}</small></span></div>{/each}
  </div>
  {#if unknown.length && !looked}<button class="do" disabled={busy} onclick={() => ask()}><Icon name="search" />{busy ? 'Asking…' : `Look up at ${together(unknown)}`}</button>{/if}
  {#if looked?.run}<div class="strip" role="status"><span>Filled in what was empty</span><button class="do" disabled={busy} onclick={() => undo(looked!.run!)}>Undo</button></div>{/if}
  {#if looked?.matches.length}<div class="cands">{#each looked.matches as m (m.id)}<Match {m} {length} label="Use this" use={people => use(m.id, people)} />{/each}</div><button class="lnk" onclick={none}>None of these</button>{/if}
  {#if looked && !looked.run && unknown.length}<form class="lookup" onsubmit={e => { e.preventDefault(); ask(words) }}><input aria-label="Other words" placeholder="Other words, or a link" bind:value={words} required maxlength="300" autocomplete="off" /><button class="do" disabled={busy}>{busy ? 'Searching…' : 'Search'}</button></form>{/if}
  {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
</section>{/if}
