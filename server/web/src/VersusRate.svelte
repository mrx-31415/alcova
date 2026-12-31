<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import type { Kind } from './lib/versus'
  import Icon from './Icon.svelte'
  /** Ratings made of the ladder. They follow it by themselves, unless someone turns that off: then what would change is shown first. What was there before can be put back. */
  let { kind, rated, follows, changed, close, done }: { kind: Kind; rated: number; /** By themselves, after each pick */ follows: boolean; /** The ladder is to be asked for again */ changed: () => Promise<void>; close: () => void; done: (said: string) => void } = $props()
  let box = $state<HTMLDialogElement>(), least = $state(3), all = $state(false), busy = $state(false), wrong = $state(''), plan = $state.raw<Schemas['LadderRatings']>(), run = 0
  const outOf10 = (r?: number | null) => (r ? (r / 10).toFixed(1) : 'None'), many = (n: number) => `${num(n)} ${n === 1 ? 'rating' : 'ratings'}`
  $effect(() => { box?.showModal() })
  $effect(() => { if (!follows) load(least, all) })
  async function load(least: number, all: boolean) {
    const mine = ++run
    try { const r = await api.get<Schemas['LadderRatings']>(`/me/ladder/ratings?kind=${kind}&least=${least}&all=${all}`); if (mine === run) plan = r } catch (e) { if (mine === run) wrong = (e as Error).message }
  }
  async function set() {
    if (!plan || busy) return
    busy = true; wrong = ''; const n = plan.changes.length
    try { await api.post('/me/ladder/ratings', { kind, changes: plan.changes.map(c => ({ id: c.id, now: c.now ?? null, rating: c.rating })) }); done(`${many(n)} set from your ladder`) } catch (e) { wrong = (e as Error).message; await load(least, all) } finally { busy = false }
  }
  async function turn() {
    if (busy) return
    busy = true; wrong = ''
    try { await api.put('/me/ladder/follow', { kind, on: !follows }); await changed() } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function back() {
    busy = true; wrong = ''
    try { const r = await api.remove<Schemas['RatingsBack']>(`/me/ladder/ratings?kind=${kind}`); done(`${many(r.back)} put back${r.kept ? `. ${num(r.kept)} you changed since stay` : ''}`) } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>

<dialog id="edit" class="tact" class:vsshort={follows} bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Set ratings from your ladder">
  <div class="ehead"><h2>Set ratings from your ladder</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="vsself"><span><b>Follow my picks</b><small>After each pick, everyone with 3 picks or more is rated by their place. A rating you give yourself from now on stays.</small></span><button class="flip" role="switch" aria-checked={follows} aria-label="Follow my picks" disabled={busy} onclick={turn}><i></i></button></div>
    {#if follows}<p class="hint2">Ratings are out of 10. The first gets 10, the last 2, and the others go evenly between. {rated ? `${many(rated)} ${rated === 1 ? 'comes' : 'come'} from your picks now.` : 'It starts once 10 have 3 picks or more.'}</p>{:else}
    <p class="hint2">Ratings are out of 10. The first gets 10, the last 2, and the others go evenly between. Picking alone never changes a rating.</p>
    <label class="few">Only those with <select bind:value={least} aria-label="Fewest picks">{#each [1, 3, 5, 10] as n (n)}<option value={n}>{n === 1 ? '1 pick' : `${n} picks`}</option>{/each}</select> or more</label>
    <label class="tick"><input type="checkbox" bind:checked={all} /><span><b>Also change ratings I set myself</b><small>Otherwise those stay as they are</small></span></label>
    {#if plan}
      {#if plan.changes.length}<table><thead><tr><th scope="col">Place</th><th scope="col">Name</th><th scope="col">Now</th><th scope="col">New</th></tr></thead><tbody>{#each plan.changes as c (c.id)}<tr><td>{c.place}</td><td class="name">{c.name}</td><td>{outOf10(c.now)}</td><td><b>{outOf10(c.rating)}</b></td></tr>{/each}</tbody></table>
      {:else}<p>Nothing would change.</p>{/if}
      <p class="hint2 after">{[plan.kept ? `${num(plan.kept)} ${plan.kept === 1 ? 'keeps' : 'keep'} the rating you gave.` : '', plan.few ? `${num(plan.few)} ${plan.few === 1 ? 'has' : 'have'} too few picks.` : '', plan.to_stash ? 'These ratings go to Stash too, with the next sync.' : ''].join(' ')}</p>
    {/if}
    {/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot">{#if rated}<button class="do" type="button" disabled={busy} onclick={back} title={follows ? 'This also turns following off' : undefined}>Put back the {many(rated)} from before</button>{/if}{#if follows}<button class="do main" type="button" onclick={close}>Done</button>{:else}<button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || !plan?.changes.length} onclick={set}>{plan?.changes.length ? `Set ${many(plan.changes.length)}` : 'Set ratings'}</button>{/if}</div>
</dialog>

<style>
  @media (min-width: 761px) { .vsshort { height: fit-content !important; max-height: 92dvh !important; } }
  .vsself { display: flex; align-items: center; justify-content: space-between; gap: 16px; margin-bottom: 12px; } .vsself small { display: block; margin-top: 2px; color: var(--dim); font-size: 14px; }
  .tick small { display: block; color: var(--dim); font-weight: 400; } .after { margin-top: 12px; }
  .few select { min-height: 40px; padding: 0 10px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); } .few { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 10px 0; } table { width: 100%; margin-top: 12px; border-collapse: collapse; font-size: 15px; font-variant-numeric: tabular-nums; } th { color: var(--dim); font-size: 13px; font-weight: 500; text-align: left; } td, th { padding: 7px 8px 7px 0; border-bottom: 1px solid var(--line); } td.name { overflow-wrap: anywhere; } td:not(.name) { white-space: nowrap; }
  :global([data-sfw][data-words]) td.name { filter: blur(.5em); }
</style>
