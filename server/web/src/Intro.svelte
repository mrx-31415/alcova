<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { time } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Where the intro ends: in this scene, and by what in all of them. */
  let { scene, plugin, at, skip, hand, mine, changed, close }: {
    scene: number; plugin: string; /** Where the video is */ at: number; /** Where this one is skipped to */ skip: number | null; /** Someone said so */ hand: boolean
    /** What counts in this scene now */ mine: string[]; /** To read it again */ changed: () => Promise<void>; close: () => void
  } = $props()
  type Word = Schemas['Word']
  let box = $state<HTMLDialogElement>(), all = $state<Word[]>([]), wrong = $state(''), busy = $state(false)
  const own = $derived((app.me?.settings ?? {}) as Record<string, unknown>), chosen = $derived(Array.isArray(own.skip_to) ? (own.skip_to as string[]) : null)
  $effect(() => { box?.showModal(); untrack(() => { api.get<Word[]>('/moments/words').then(w => (all = w), e => (wrong = (e as Error).message)) }) })
  async function put(f: () => Promise<unknown>) { if (busy) return; busy = true; wrong = ''; try { await f(); await changed() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const set = (settings: Record<string, unknown>) => put(async () => { await api.patch('/me', { settings }); if (app.me) app.me.settings = { ...own, ...settings } as typeof app.me.settings })
  const ends = (seconds: number | null) => put(() => api.put(`/scenes/${scene}/intro`, { seconds }))
  const flip = (l: string) => { const had = chosen ?? mine; return set({ skip_to: had.includes(l) ? had.filter(x => x !== l) : [...had, l] }) }
  const here = $derived(Math.round(at * 10) / 10)
</script>
<dialog id="edit" class="intro" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Skip intro">
  <div class="ehead"><h2>Skip intro</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="iset"><span><b>Skip it by itself</b><small>When a video plays from its start. You can go back</small></span><button class="flip" role="switch" aria-checked={own.skip_intro === true} aria-label="Skip it by itself" disabled={busy} onclick={() => set({ skip_intro: own.skip_intro !== true })}><i></i></button></div>
    <h3>In this scene</h3>
    <p role="status">{skip != null ? `It goes to ${time(skip)}` : 'There is no intro to skip'}{hand ? ', set by hand' : ''}.</p>
    {#if app.me?.can_edit}<div class="ibtns"><button class="do" disabled={busy || here < 1} onclick={() => ends(here)}>{here < 1 ? 'Ends where the video is' : `Ends here, at ${time(here)}`}</button>{#if skip != null}<button class="do" disabled={busy} onclick={() => ends(0)}>No intro</button>{/if}{#if hand}<button class="do" disabled={busy} onclick={() => ends(null)}>As {plugin} found it</button>{/if}</div>{/if}
    <h3>In every scene</h3>
    <p>It ends at the first of these. This is your own choice.</p>
    <div class="iwords"><label class="tick"><input type="radio" name="by" checked={!chosen} disabled={busy} onchange={() => set({ skip_to: null })} />What {plugin} suggests</label><label class="tick"><input type="radio" name="by" checked={!!chosen} disabled={busy} onchange={() => set({ skip_to: mine })} />Those I choose</label></div>
    {#if chosen}<div class="iwords all" role="group" aria-label="What ends the intro">{#each all as w (w.label)}<label class="tick"><input type="checkbox" checked={chosen.includes(w.label)} disabled={busy} onchange={() => flip(w.label)} /><span>{w.tag?.name ?? w.label}</span></label>{/each}</div>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
</dialog>
<style>
  dialog#edit.intro { height: fit-content; max-height: 88dvh; width: min(520px, calc(100vw - 24px)); max-width: none; margin: auto; border-radius: calc(18px * var(--rs)); }
  .ebody { padding-bottom: 18px; } h3 { margin: 18px 0 2px; font-size: 16px; } p { margin: 0 0 8px; color: var(--dim); } p.wrong { color: var(--bad); }
  .iset { display: flex; align-items: center; justify-content: space-between; gap: 14px; min-height: 52px; } .iset small { display: block; color: var(--dim); }
  .ibtns { display: flex; flex-wrap: wrap; gap: 8px; }
  .iwords { display: grid; } .iwords.all { grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr)); column-gap: 14px; margin-top: 4px; padding-top: 4px; box-shadow: 0 -1px var(--line); }
  .tick { display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 40px; } .tick span { min-width: 0; overflow-wrap: anywhere; } .tick input { flex: none; width: 20px; height: 20px; accent-color: var(--accent); } @media (pointer: coarse) { .tick { min-height: 44px; } }
</style>
