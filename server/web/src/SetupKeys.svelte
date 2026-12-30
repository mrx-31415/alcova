<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Keys for the databases that are asked for details. Those the connected Stash has can be used here too, without seeing them. */
  let { services = $bindable(), stash }: { services: Schemas['Known'][]; /** Stash is connected and can be asked */ stash: boolean } = $props()
  let theirs = $state.raw<Schemas['StashService'][]>([]), brought = $state<Record<string, string>>({}), names = $state<Record<string, string>>({}), open = $state(''), key = $state(''), address = $state(''), wrong = $state(''), busy = $state(''), asked = $state(false)
  const read = async () => { services = await api.get<Schemas['Known'][]>('/services') }
  // It is good to know, but nothing is lost if Stash doesn't answer.
  $effect(() => { if (stash && !untrack(() => asked)) { asked = true; api.get<Schemas['StashService'][]>('/stash/services').then(l => (theirs = l)).catch(() => {}) } })
  const has = $derived(new Set(services.filter(s => s.has_key).map(s => s.endpoint)))
  const offer = $derived(theirs.filter(t => !has.has(t.endpoint) && !(t.endpoint in brought)))
  const says = (l: string[]) => l.length < 2 ? l.join('') : l.slice(0, -1).join(', ') + ' and ' + l[l.length - 1]
  const about: Record<string, string> = { StashDB: 'The largest, with details from its community', ThePornDB: 'Sites, films and scenes', FansDB: 'Scenes from fan sites' }
  // Also those of Stash that Alcova doesn't know, once their key didn't work.
  const rows = $derived([...services, ...theirs.filter(t => brought[t.endpoint] && !services.some(s => s.endpoint === t.endpoint)).map(t => ({ ...t, has_key: false }))])
  const name = (s: { name: string; endpoint: string }) => names[s.endpoint] ?? theirs.find(t => t.endpoint === s.endpoint)?.name ?? s.name
  async function doing(what: string, f: () => Promise<unknown>) { busy = what; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } busy = '' }
  const bring = () => doing('bring', async () => {
    for (const b of await api.post<Schemas['BroughtService'][]>('/stash/services', { endpoints: offer.map(o => o.endpoint) })) { brought[b.endpoint] = b.error ?? ''; names[b.endpoint] = b.name }
    await read()
  })
  const keep = (endpoint: string) => doing(endpoint || 'other', async () => { await api.put('/services', { endpoint: endpoint || address, key }); delete brought[endpoint]; open = key = address = ''; await read() })
  const forget = (endpoint: string) => doing(endpoint, async () => { await api.delete('/services?endpoint=' + encodeURIComponent(endpoint)); delete brought[endpoint]; await read() })
</script>
{#snippet form(endpoint: string, title: string)}<form class="key2" onsubmit={e => { e.preventDefault(); keep(endpoint) }}>
  {#if !endpoint}<input aria-label="Address" placeholder="https://example.com/graphql" bind:value={address} required autocapitalize="off" spellcheck="false" />{/if}
  <input type="password" aria-label="API key for {title}" placeholder="Paste the key from your account page" bind:value={key} required autocomplete="off" />
  <div class="buttons"><button class="do main" disabled={!!busy}>{busy === (endpoint || 'other') ? 'Trying it…' : 'Save key'}</button><button class="do" type="button" onclick={() => { open = key = '' }}>Cancel</button></div></form>{/snippet}
{#if offer.length}<div class="sets lit2" role="group" aria-label="Keys in Stash"><div class="set1"><div><h3>Your Stash has {offer.length === 1 ? 'a key' : `${num(offer.length)} keys`}</h3><p>For {says(offer.map(o => o.name))}. Alcova can use {offer.length === 1 ? 'it' : 'them'} too, so you don't have to look {offer.length === 1 ? 'it' : 'them'} up.</p></div><button class="do main" disabled={!!busy} onclick={bring}>{busy === 'bring' ? 'Trying…' : offer.length === 1 ? 'Use it' : 'Use them'}</button></div></div>{/if}
<div class="sets" role="group" aria-label="Databases">{#each rows as s (s.endpoint)}
  <div class="set1 row2"><div><h3>{name(s)}</h3>{#if brought[s.endpoint]}<p class="bad" role="alert">The key from Stash didn't work: {brought[s.endpoint]}</p>{:else}<p>{s.has_key ? s.endpoint in brought ? 'Works, with the key from Stash' : 'The key works' : about[s.name] ?? s.endpoint}</p>{/if}</div>
    {#if s.has_key}<span class="ok2"><Icon name="check" />Ready</span><button class="link2" disabled={!!busy} aria-label="Remove the key for {name(s)}" onclick={() => forget(s.endpoint)}>Remove</button>
    {:else if open !== s.endpoint}<button class="do" disabled={!!busy} aria-label="Add key for {name(s)}" onclick={() => { open = s.endpoint; key = '' }}>Add key</button>{/if}</div>
  {#if open === s.endpoint}{@render form(s.endpoint, name(s))}{/if}{/each}
  {#if open === 'other'}{@render form('', 'it')}{:else}<button class="link2 other" onclick={() => { open = 'other'; key = '' }}>Another database</button>{/if}</div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<style>
  .sets { box-shadow: inset 0 0 0 1px var(--line); } .lit2 { box-shadow: inset 0 0 0 2px var(--accent); } .row2 { gap: 6px 14px; } .row2 > div { flex: 1; min-width: 0; }
  .do { flex: none; } .ok2 { flex: none; display: flex; align-items: center; gap: 5px; color: var(--good); font-weight: 600; font-size: 14.5px; } .ok2 :global(svg) { width: 17px; height: 17px; }
  .link2 { flex: none; min-height: 44px; color: var(--accent); font-weight: 600; } .link2:hover { text-decoration: underline; } .other { padding: 4px 0; } .bad { color: var(--warn); }
  .key2 { display: grid; gap: 10px; padding: 0 0 16px; } .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  input { width: 100%; height: 48px; padding: 0 14px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); box-shadow: inset 0 0 0 1px var(--line); font-size: 16px; }
</style>
