<script module lang="ts">
  import { tick } from 'svelte'
  import type { Part } from './lib/filter'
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
  import Icon from './Icon.svelte'
  let { parts }: { parts: Part[] } = $props()
  /** Among moments it is the scene that is a favourite, not the moment. */
  const say = (p: Part) => (p.key === 'fav' && app.page === 'moments' ? 'Favourite scenes' : p.text)
</script>
{#each parts as p (p.key)}
  <span class="chip" class:not={p.not} class:away={p.off}>
    {#if p.edit}<button title="Change" onclick={() => open(p)}>{p.not ? 'Not ' : ''}{say(p)}</button>{:else}<span class="fixed">{p.not ? 'Not ' : ''}{say(p)}</span>{/if}
    <button class="rm" aria-label="Remove {say(p)}" onclick={e => { const it = e.currentTarget; p.drop(); app.changed(); onwards(it) }}><Icon name="close" /></button>
  </span>
{/each}
