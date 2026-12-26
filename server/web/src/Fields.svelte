<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ago, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Every custom field there is: what it is called and means, whether it shows, and taking it off everything. */
  type Kind = 'scene' | 'performer'
  type Name = Schemas['CustomName']
  type Gone = Schemas['CustomRemoved']
  const KINDS: { kind: Kind; title: string; one: string; many: string }[] = [{ kind: 'scene', title: 'Fields of scenes', one: 'scene', many: 'scenes' }, { kind: 'performer', title: 'Fields of performers', one: 'performer', many: 'performers' }]
  let all = $state<Record<Kind, { names: Name[]; gone: Gone[] }> | null>(null), wrong = $state(''), busy = $state(false)
  /** The one that is open, as `kind field`, and what was typed for it. */
  let open = $state(''), label = $state(''), about = $state(''), hidden = $state(false), sure = $state(''), done = $state<{ kind: Kind; field: string; said: string } | null>(null)
  const of = (kind: Kind) => Promise.all([api.get<Name[]>('/custom/' + kind), api.get<Gone[]>(`/custom/${kind}/removed`)]).then(([names, gone]) => ({ names, gone }))
  async function read() { try { const [scene, performer] = await Promise.all([of('scene'), of('performer')]); all = { scene, performer } } catch (e) { wrong = (e as Error).message } }
  $effect(() => { void app.revision; untrack(read) })
  async function run(f: () => Promise<unknown>) { wrong = ''; busy = true; try { await f(); await read(); return true } catch (e) { wrong = (e as Error).message; return false } finally { busy = false } }
  const count = (n: number, k: (typeof KINDS)[number]) => `${num(n)} ${n === 1 ? k.one : k.many}`
  function edit(kind: Kind, n: Name) { wrong = sure = ''; done = null; open = `${kind} ${n.field}`; label = n.label ?? ''; about = n.about ?? ''; hidden = !!n.hidden }
  async function save(kind: Kind, field: string) { if (await run(() => api.patch('/custom/' + kind, { field, label: label.trim() || null, about: about.trim() || null, hidden }))) open = '' }
  async function act(kind: Kind, field: string, what: Schemas['CustomFate'], said = '') { if (await run(() => api.post(`/custom/${kind}/removed`, { fields: [field], do: what }))) { open = sure = ''; done = said ? { kind, field, said } : null } }
</script>
<h2>Custom fields</h2><p class="scope">For everyone on this server</p>
<p class="mock">Names and values you or a plugin put on scenes and performers. They stay in Alcova: nothing here changes Stash.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if done}{@const d = done}<div class="strip" role="status"><span>{d.said}</span><button class="do" disabled={busy} onclick={() => act(d.kind, d.field, 'restore')}>Undo</button><button class="ex" aria-label="Close" onclick={() => (done = null)}><Icon name="close" /></button></div>{/if}
{#snippet part(k: (typeof KINDS)[number], here: { names: Name[]; gone: Gone[] })}
  <section class="sets"><div class="set1 tall" role="group" aria-label={k.title}><h3>{k.title}</h3>
    <div class="lines">{#each here.names as n (n.field)}{@const id = `${k.kind} ${n.field}`}{@const name = n.label ?? n.field}
      <div class:off1={n.hidden}><span><b>{name}{#if n.hidden}<em>Hidden</em>{/if}</b>{#if n.about}<small class="about1">{n.about}</small>{/if}<small>{#if n.label}{n.field} · {/if}{count(n.count, k)} · {n.numbers ? 'numbers' : 'text'}{n.example ? ` · such as ${n.example}` : ''}</small></span>
        {#if open !== id}<button class="do" aria-label="Edit {name}" onclick={() => edit(k.kind, n)}>Edit</button>{/if}</div>
      {#if open === id}<form onsubmit={e => { e.preventDefault(); save(k.kind, n.field) }}>
        <label><span>Show as</span><input type="text" maxlength="64" autocomplete="off" placeholder={n.field} bind:value={label} /></label>
        <label><span>What it is for</span><textarea rows="2" maxlength="500" bind:value={about}></textarea></label>
        <div class="hide1"><span>Hide it on pages and in filters</span><button type="button" class="flip" role="switch" aria-checked={hidden} aria-label="Hide {name}" onclick={() => (hidden = !hidden)}><i></i></button></div>
        {#if sure === id}<p role="status">This takes it off {count(n.count, k)}. You can put it back later.</p><div class="buttons"><button type="button" class="do main" disabled={busy} onclick={() => act(k.kind, n.field, 'remove', `Removed ${name} from ${count(n.count, k)}`)}>Remove it</button><button type="button" class="do" onclick={() => (sure = '')}>Keep it</button></div>
        {:else}<div class="buttons"><button class="do main" disabled={busy}>Save</button><button type="button" class="do" onclick={() => (open = '')}>Cancel</button><button type="button" class="do danger" onclick={() => (sure = id)}>Remove everywhere…</button></div>{/if}
      </form>{/if}
    {:else}<p>None yet. Add one on the page of a {k.one}.</p>{/each}</div></div>
    {#if here.gone.length}<div class="set1 tall" role="group" aria-label="Removed from {k.many}"><div><h3>Removed</h3><p>Their values are kept until you delete them. A sync from Stash doesn't bring these fields back.</p></div>
      <div class="lines">{#each here.gone as g (g.field)}{@const id = `gone ${k.kind} ${g.field}`}{@const name = g.label ?? g.field}
        <div class="wrap1"><span><b>{name}</b><small>{count(g.count, k)}{g.at ? ` · ${ago(g.at)}` : ''}</small></span>
          <span class="buttons">{#if sure === id}<button class="do main" disabled={busy} onclick={() => act(k.kind, g.field, 'forget')}>Delete for good</button><button class="do" onclick={() => (sure = '')}>Keep</button>
          {:else}<button class="do" disabled={busy} aria-label="Put back {name}" onclick={() => act(k.kind, g.field, 'restore')}>Put back</button><button class="do danger" aria-label="Delete {name}" onclick={() => (sure = id)}>Delete…</button>{/if}</span></div>{/each}</div></div>{/if}
  </section>
{/snippet}
{#if all}<div id="s-scenes">{@render part(KINDS[0], all.scene)}</div><div id="s-performers" class="next1">{@render part(KINDS[1], all.performer)}</div>{/if}
<style>
  .next1 { margin-top: 24px; }
  .lines small { overflow-wrap: anywhere; }
  .lines .about1 { color: var(--ink); white-space: pre-wrap; }
  em { font-style: normal; font-size: 12px; font-weight: 650; color: var(--dim); margin-left: 8px; }
  .off1 b { color: var(--dim); }
  form { display: grid; gap: 10px; padding: 4px 0 16px; }
  form label { display: grid; gap: 4px; color: var(--dim); font-size: 14px; }
  form :is(input, textarea) { width: 100%; min-height: 44px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font: inherit; font-size: 16px; padding: 0 12px; }
  form textarea { padding: 10px 12px; resize: vertical; }
  .hide1 { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; }
</style>
