<script lang="ts">
  import { flip } from 'svelte/animate'
  import type { Schemas } from './lib/api'
  import { num } from './lib/format'
  import { around, type Kind, type Moved } from './lib/versus'
  import Picture from './Picture.svelte'
  import VersusCups from './VersusCups.svelte'
  /** Where everyone stands, beside the pair: the two asked about and the two just picked between, with who is next to them. */
  let { ladder, kind, asked, moved, rate, page }: { ladder: Schemas['Ladder']; kind: Kind; asked: number[]; moved: Moved[]; rate: () => void; /** Where the whole ladder is */ page: string } = $props()
  let whole = $state(false), box = $state<HTMLElement>()
  const rows = $derived(around(ladder.rungs.map(r => r.id), whole ? null : [...asked, ...moved.map(m => m.id)])), by = $derived(new Map(ladder.rungs.map((r, i) => [r.id, { ...r, place: i + 1 }]))), went = $derived(new Map(moved.map(m => [m.id, m.by])))
  const ms = matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 420, all = $derived({ performer: 'performers', studio: 'studios', tag: 'tags' }[kind])
  // Who was picked comes into view in the strip of a phone, and in a long ladder.
  $effect(() => { const id = moved[0]?.id, b = box; if (id == null || !b) return; const e = b.querySelector<HTMLElement>(`[data-rung="${id}"]`); if (e) b.scrollTo({ left: e.offsetLeft - b.clientWidth / 2 + e.offsetWidth / 2, top: e.offsetTop - b.clientHeight / 2 + e.offsetHeight / 2, behavior: ms ? 'smooth' : 'auto' }) })
</script>

<aside class="ladder" aria-label="Your ladder">
  <div class="vshead"><h2>Your ladder</h2><span class="vsto">{#if ladder.rungs.length > 9}<button class="lnk" aria-pressed={whole} onclick={() => (whole = !whole)}>{whole ? 'Around these' : 'Everyone'}</button>{/if}{#if ladder.rungs.length}<a href={page}>Open</a>{/if}</span></div>
  <div class="full"><progress max={ladder.of || 1} value={ladder.rungs.length} aria-label="How much of the ladder is filled"></progress><small>{num(ladder.rungs.length)} of {num(ladder.of)} {all}</small></div>
  {#if !rows.length}<p class="vsnone">Pick one, and both get their first place here.</p>
  {:else}<ol bind:this={box}>
    {#each rows as r (typeof r === 'number' ? r : `more ${r.after}`)}
      <li animate:flip={{ duration: ms }} class:vsgap={typeof r !== 'number'} class:vsasked={typeof r === 'number' && asked.includes(r)} class:up={typeof r === 'number' && (went.get(r) ?? 0) > 0} data-rung={typeof r === 'number' ? r : undefined}>
        {#if typeof r !== 'number'}<span aria-label="{num(r.more)} more">{num(r.more)} more</span>
        {:else}{@const x = by.get(r)!}{@const n = went.get(r)}
          <b class="place">{x.place}</b><span class="pic" class:vslogo={kind === 'studio'}>{#if x.picture}<Picture hash={x.picture} sizes="40px" />{/if}</span>
          <span class="vswho"><span class="vstop1"><span class="vsname">{x.name}</span><VersusCups n={x.cups} /></span><span class="vsdots" role="img" aria-label="{x.won} won, {x.lost} lost, {x.same} the same">{#each x.last.slice(-8) as d, i (i)}<i class={d}></i>{/each}</span></span>
          {#if x.rating != null}<small class="vsstar" title="Your rating, out of 10">★ {(x.rating / 10).toFixed(1)}</small>{/if}
          {#if n}<em class:down={n < 0}>{n > 0 ? '▲' : '▼'}{Math.abs(n)}</em>{:else if n === 0 && moved.find(m => m.id === r)?.first}<em>New</em>{/if}
        {/if}
      </li>
    {/each}
  </ol>{/if}
  {#if ladder.rungs.length > 1}<button class="do" onclick={rate}>{ladder.follows ? 'Ratings…' : 'Set ratings from this…'}</button>{/if}
</aside>

<style>
  .ladder { display: flex; flex-direction: column; gap: 10px; min-width: 0; min-height: 0; padding: 14px; border-radius: calc(18px * var(--rs)); background: var(--pane); } .vshead { display: flex; align-items: center; justify-content: space-between; gap: 8px; } h2 { margin: 0; font-size: 17px; }
  .full { display: grid; gap: 4px; } progress { width: 100%; height: 6px; accent-color: var(--accent); } small, .vsnone { margin: 0; color: var(--dim); font-size: 13px; font-variant-numeric: tabular-nums; }
  ol { position: relative; flex: 1; display: flex; flex-direction: column; gap: 4px; min-height: 0; margin: 0; padding: 3px; overflow-y: auto; list-style: none; } li { display: flex; flex: none; align-items: center; gap: 8px; min-height: 46px; padding: 3px 6px; border-radius: calc(10px * var(--rs)); transition: background .3s; }
  .vsgap { justify-content: center; min-height: 22px; padding: 0; color: var(--dim); font-size: 12px; } .vsasked { background: var(--up); } .up { background: color-mix(in srgb, var(--accent) 26%, transparent); }
  .place { min-width: 26px; color: var(--dim); font-size: 13px; text-align: right; font-variant-numeric: tabular-nums; } .pic { position: relative; flex: none; width: 32px; height: 40px; overflow: hidden; border-radius: calc(7px * var(--rs)); background: var(--up); } .pic :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: 50% 15%; } .vslogo :global(img) { padding: 3px; object-fit: contain; object-position: 50%; }
  .vsstar { flex: none; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; } @media (max-width: 1079px) { .vsstar { display: none; } }
  .vstop1 { display: flex; align-items: center; gap: 6px; min-width: 0; } .vswho { display: grid; flex: 1; gap: 4px; min-width: 0; } .vsname { overflow: hidden; font-size: 14px; text-overflow: ellipsis; white-space: nowrap; } .vsdots { display: flex; gap: 3px; height: 6px; } i { width: 6px; height: 6px; border-radius: 50%; background: var(--dim); } i.w { background: #4cc38a; } i.l { background: #e5686d; }
  em { flex: none; padding: 0; background: none; color: #4cc38a; font-size: 12px; font-style: normal; font-weight: 650; font-variant-numeric: tabular-nums; } em.down { color: #e5686d; }
  :global([data-sfw][data-words]) .vsname { filter: blur(.5em); }
  .vsto { display: flex; align-items: center; gap: 14px; font-size: 14px; } .vsto :is(a, button) { padding: 0; line-height: 1.2; } .vsto a { color: var(--accent); font-weight: 600; }
  @media (min-width: 1080px) and (max-height: 960px) { .ladder { gap: 6px; padding: 10px 12px; } li { min-height: 42px; } .full { display: flex; align-items: center; gap: 10px; } progress { flex: 1; } }
  /* It is on the page of the ladder too. */
  @media (min-width: 1080px) and (max-height: 720px) { .ladder > .do { display: none; } }
  @media (max-width: 1079px) {
    .ladder { gap: 6px; max-height: none; padding: 8px 10px; } .vshead, .vsnone { font-size: 13px; } h2 { font-size: 14px; } .full { display: flex; align-items: center; gap: 10px; } progress { flex: 1; } ol { flex-direction: row; overflow: auto hidden; } li { position: relative; flex-direction: column; gap: 0; min-height: 0; padding: 0; } li.vsgap { align-self: center; padding: 0 4px; } .vswho { display: none; } .pic { width: 38px; height: 46px; } .place { position: absolute; z-index: 1; bottom: 0; left: 0; min-width: 18px; padding: 0 3px; border-radius: 6px; background: #000a; color: #fff; font-size: 11px; text-align: center; } em { position: absolute; z-index: 1; top: 0; right: 0; padding: 0 3px; border-radius: 6px; background: #000c; font-size: 11px; } .vsasked .pic, .up .pic { box-shadow: 0 0 0 2px var(--accent); } .vsasked, .up { background: none; } .ladder > .do { align-self: start; min-height: 44px; }
  }
</style>
