<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Finding details for many scenes: what may be filled in, and what happens to performers who aren't here yet. */
  let { n, ask, started, close }: { n: number; ask: Record<string, unknown>; started: (n: number) => void; close: () => void } = $props()
  const FIELDS: [string, string][] = [['title', 'Title'], ['studio', 'Studio'], ['date', 'Date'], ['performers', 'Performers'], ['tags', 'Tags'], ['cover', 'Cover'], ['details', 'About'], ['code', 'Code'], ['director', 'Director'], ['links', 'Links']]
  let off = $state<string[]>([]), people = $state<'full' | 'name' | 'no'>('full'), wrong = $state(''), busy = $state(false)
  let box = $state<HTMLDialogElement>()
  $effect(() => { box?.showModal() })
  const word = $derived(n === 1 ? 'scene' : 'scenes')
  async function start() {
    busy = true; wrong = ''
    try { started((await api.post<Schemas['HowMany']>('/scenes/find-details', { ...ask, want: { fields: FIELDS.map(f => f[0]).filter(f => !off.includes(f)), people } })).scenes) }
    catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>
<dialog id="edit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Find details">
  <div class="ehead"><h2>Find details for {num(n)} {word}</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <section class="fa"><h3>Fill in</h3><div class="sug">{#each FIELDS as [k, t] (k)}{@const on = !off.includes(k)}<button type="button" aria-pressed={on} onclick={() => (off = on ? [...off, k] : off.filter(x => x !== k))}>{#if on}<Icon name="check" />{/if}{t}</button>{/each}</div></section>
    {#if !off.includes('performers')}<section class="fa"><h3>Performers you don’t have yet</h3><div class="seg" role="group" aria-label="Performers you don’t have yet">{#each [['full', 'Add with details'], ['name', 'Name only'], ['no', 'Leave out']] as [k, t] (k)}<button type="button" aria-pressed={people === k} onclick={() => (people = k as typeof people)}>{t}</button>{/each}</div></section>{/if}
    <section class="fa"><h3>Only certain matches are used</h3><p>Only empty fields are filled in, so what you typed stays. Unclear matches wait as suggestions on each scene’s page, and new scenes on their own page. The whole run can be undone.</p></section>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={busy || off.length === FIELDS.length} onclick={start}>Start</button></div>
</dialog>
