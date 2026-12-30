<script module lang="ts">
  import { tick } from 'svelte'
  import type { Choice, Joined, Part } from './lib/filter'
  import { app } from './lib/state.svelte'
  /** What was pressed goes away with what it removed: the focus moves to the next chip, else to the panel it was in, else to Filter. */
  export async function onwards(from: HTMLElement) {
    const all = [...from.closest('.chips')?.querySelectorAll<HTMLElement>('.chip .rm') ?? []], i = all.indexOf(from), near = i < 0 ? [] : [all[i + 1], all[i - 1]], panel = from.closest('#side')
    await tick()
    const seen = (e?: HTMLElement | null) => !!e?.isConnected && e.checkVisibility()
    const to = [...near, panel?.querySelector<HTMLElement>('.top .x'), panel?.querySelector<HTMLElement>('.saved .toggle'), ...['filter', 'dfilter'].map(x => document.getElementById(x))].find(seen)
    if (!from.isConnected) to?.focus({ preventScroll: true })
  }
  /** To where a part is chosen in the panel: its boxes with what is in them selected, or its row in a list. A condition opens by itself. */
  async function open(p: Part) {
    app.edit(p); await tick()
    const box = [p.key, p.key.split(':')[0]].map(k => document.querySelector<HTMLElement>(`#side [data-edit="${CSS.escape(k)}"]`)).find(x => x); if (!/^(cond|custom):/.test(p.key)) app.editing = ''; if (!box) return
    for (let fold = box.closest('details'); fold; fold = fold.parentElement?.closest('details') ?? null) fold.open = true
    const all = box instanceof HTMLButtonElement ? [box] : [...box.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLButtonElement>('input,select,button[aria-pressed=true]')], to = all.find(x => x.value !== '') ?? all[0]
    to?.focus({ preventScroll: true }); box.scrollIntoView({ block: 'center' }); box.animate([{ boxShadow: '0 0 0 3px var(--accent)' }, { boxShadow: '0 0 0 3px transparent' }], { duration: 1200, easing: 'ease-in' }); if (to instanceof HTMLInputElement) to.select()
  }
</script>
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  let { parts = [], joined, turn, group }: { parts?: Part[]; /** With the words between them */ joined?: Joined; /** What pressing the word before this one does, if it can be turned */ turn?: (j: Joined, i: number) => (() => void) | undefined; /** Shows a group in its place */ group?: Snippet<[Choice]> } = $props()
  /** Among moments it is the scene that is a favourite, not the moment. */
  const say = (p: Part) => (p.key === 'fav' && app.page === 'moments' ? 'Favourite scenes' : p.text)
</script>
{#snippet chip(p: Part)}
  <span class="chip" class:not={p.not} class:away={p.off}>
    {#if p.edit}<button title="Change" onclick={() => open(p)}>{p.not ? 'Not ' : ''}{say(p)}</button>{:else}<span class="fixed">{p.not ? 'Not ' : ''}{say(p)}</span>{/if}
    <button class="rm" aria-label="Remove {say(p)}" onclick={e => { const it = e.currentTarget; p.drop(); app.changed(); onwards(it) }}><Icon name="close" /></button>
  </span>
{/snippet}
{#snippet tree(j: Joined)}{#each j.all as x, i ('all' in x ? 'of:' + i : x.key)}{#if i}{@const press = turn?.(j, i)}{#if press}<button class="by" title={j.by === 'and' ? 'Press if one of them is enough' : 'Press if each has to fit'} aria-label="{j.by}: change to {j.by === 'and' ? 'or' : 'and'}" onclick={press}>{j.by}</button>{:else}<small class="by">{j.by}</small>{/if}{/if}{#if 'all' in x}<span class="both">{@render tree(x)}</span>{:else if x.group && group}{@render group(x.group)}{:else}{@render chip(x)}{/if}{/each}{/snippet}
{#if joined}{@render tree(joined)}{:else}{#each parts as p (p.key)}{@render chip(p)}{/each}{/if}
<style>
  .by { align-self: center; padding: 0; color: var(--dim); font-size: 13px; font-weight: 600; }
  button.by { min-height: 32px; padding: 0 9px; border-radius: 16px; box-shadow: inset 0 0 0 1.5px var(--line); color: var(--accent); }
  button.by:hover { background: var(--up); }
  /* As high as the choices beside it, and easier to hit than it looks. */
  button.by { position: relative; min-width: 42px; } button.by::after { content: ''; position: absolute; inset: -6px -3px; }
  /* What belongs together first. */
  .both { display: flex; flex-wrap: wrap; gap: 6px; max-width: 100%; margin: -4px 0; padding: 4px; border-radius: calc(11px * var(--rs)); box-shadow: inset 0 0 0 1.5px var(--line); }
</style>
