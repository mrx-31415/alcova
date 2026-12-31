<script lang="ts">
  import { board, FINALS, type Cup, type One } from './lib/matchups'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** All matches of a tournament, round after round. */
  let { run, by, now }: { run: Cup; by: Map<number, One>; now: number[] } = $props()
  const rounds = $derived(board(run)), last = $derived(run.round.length < 2 ? run.round[0] : 0)
  const put = (box: HTMLElement) => { const e = box.querySelector<HTMLElement>('.vslive'); if (e) box.scrollTo({ left: e.offsetLeft - 40 }); else if (last) box.scrollTo({ left: box.scrollWidth }) }
</script>

{#snippet who(id: number | undefined, won: number | undefined)}{@const o = id ? by.get(id) : undefined}<span class="vsone" class:vswon={!!won && won === id} class:vsout={!!won && won !== id}><span class="vsface">{#if o?.picture}<Picture hash={o.picture} sizes="30px" />{/if}</span><span class="vsn">{o?.name ?? ''}</span></span>{/snippet}
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="vsboard" tabindex="0" role="region" aria-label="The tournament" {@attach put}>
  {#each rounds as r, i (i)}<div class="vscol"><b>{FINALS[r.length * 2] ?? `Last ${r.length * 2}`}</b><div>{#each r as m, k (k)}<div class="vscell" class:vslit={!!m.won}><div class="vsm" class:vslive={!m.won && !!m.a && !!m.b && now.includes(m.a) && now.includes(m.b)}>{@render who(m.a, m.won)}{@render who(m.b, m.won)}</div></div>{/each}</div></div>{/each}
  <div class="vscol"><b>Winner</b><div><div class="vscell"><div class="vsm vschamp" class:vsthere={!!last}>{#if last}<Icon name="cup" />{/if}{@render who(last || undefined, last)}</div></div></div></div>
</div>

<style>
  .vsboard { display: flex; gap: 26px; max-width: 100%; padding: 12px 14px 14px; overflow-x: auto; border-radius: calc(18px * var(--rs)); background: var(--pane); text-align: left; } .vscol { display: flex; flex: 1 0 158px; flex-direction: column; gap: 6px; min-width: 0; } .vscol > b { color: var(--dim); font-size: 13px; font-weight: 600; } .vscol > div { display: flex; flex: 1; flex-direction: column; }
  .vscell { position: relative; display: flex; flex: 1; align-items: center; padding: 4px 0; } .vsm { display: grid; flex: 1; gap: 2px; min-width: 0; padding: 3px; border-radius: 10px; background: var(--up); }
  .vscol:not(:last-child) .vscell::after { position: absolute; right: -14px; width: 13px; height: 50%; border: solid var(--line); border-width: 0 2px 0 0; content: ''; } .vscol:not(:last-child) .vscell:nth-child(odd)::after { top: 50%; border-top-width: 2px; border-top-right-radius: 6px; } .vscol:not(:last-child) .vscell:nth-child(even)::after { bottom: 50%; border-bottom-width: 2px; border-bottom-right-radius: 6px; } .vscell:only-child::after { height: 0 !important; width: 25px !important; right: -26px !important; }
  .vscol:not(:last-child) .vscell.vslit::after { border-color: var(--accent); }
  .vsone { display: flex; align-items: center; gap: 6px; height: 26px; min-width: 0; border-radius: 7px; } .vsface { position: relative; flex: none; width: 22px; height: 26px; overflow: hidden; border-radius: 6px; background: var(--bg2); } .vsface :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: 50% 15%; } .vsn { overflow: hidden; font-size: 13px; text-overflow: ellipsis; white-space: nowrap; }
  .vswon .vsn { color: var(--accent); font-weight: 700; } .vsout { opacity: .4; } .vslive { box-shadow: 0 0 0 2px var(--accent), 0 0 16px color-mix(in srgb, var(--accent) 45%, transparent); } .vschamp { display: flex; align-items: center; gap: 6px; padding: 8px; } .vsthere { box-shadow: 0 0 0 2px var(--accent3), 0 0 22px color-mix(in srgb, var(--accent3) 50%, transparent); } .vschamp :global(svg) { color: var(--accent3); }
  :global([data-sfw][data-words]) .vsn { filter: blur(.5em); }
</style>
