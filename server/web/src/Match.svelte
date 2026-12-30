<script lang="ts">
  import { picture as address, type Schemas } from './lib/api'
  import { day, time, together } from './lib/format'
  import Icon from './Icon.svelte'
  import Lengths from './Lengths.svelte'
  /** A scene at a service that this file may be. */
  let { m, length, picture, label, use }: { m: Schemas['Candidate']; /** Of one's own file */ length?: number | null; /** One that is here already, for an example */ picture?: string; label: string; use: (people: Record<string, string>) => void } = $props()
  let who = $state<Record<string, string>>({}), broken = $state(false)
  const names = new Intl.DisplayNames(['en'], { type: 'region' })
  const land = (c: string) => (/^[A-Z]{2}$/.test(c) ? (names.of(c) ?? c) : c)
  const unclear = $derived(m.performers.filter(p => p.state === 'unclear')), fresh = $derived(m.performers.filter(p => p.state === 'new' || who[p.id] === 'new')), left = $derived(m.performers.filter(p => p.state === 'left'))
</script>
<div class="cand">
  <span class="pic">{#if m.has_picture && !broken}<img src={picture ? address(picture, 480) : `/api/v1/matches/${m.id}/picture`} alt="" loading="lazy" onerror={() => (broken = true)} />{/if}</span>
  <div><b>{m.title ?? 'Untitled'}</b><small>{[m.studio, day(m.date), length && m.duration ? '' : time(m.duration), m.performers.map(p => p.name).join(', ')].filter(Boolean).join(' · ')}</small>
    <Lengths ours={length} theirs={m.duration} />
    <small class="why" class:sure={m.sure}>{#if m.sure}<Icon name="check" />{/if}{#if m.page}<a href={m.page} target="_blank" rel="noreferrer noopener">{m.service}</a>{:else}{m.service}{/if}: {m.why}</small>
    {#if fresh.length}<small class="adds">Adds {together(fresh.map(p => p.name))}, with details</small>{/if}
    {#if left.length}<small>Leaves out {together(left.map(p => p.name))}</small>{/if}
    {#if m.new_tags.length}<small class="adds">Adds the {m.new_tags.length === 1 ? 'tag' : 'tags'} {together(m.new_tags.length > 8 ? [...m.new_tags.slice(0, 8), `${m.new_tags.length - 8} more`] : m.new_tags)}</small>
    {:else if m.other_tags}<small>{m.other_tags === 1 ? "1 tag you don't have is" : `${m.other_tags} tags you don't have are`} left out</small>{/if}</div>
  <button class="do" disabled={unclear.some(p => !who[p.id])} onclick={() => use({ ...who })}>{label}</button>
  {#each unclear as p (p.id)}<div class="whois" role="group" aria-label="Is {p.name} someone you have?"><span>The site lists <b>{p.name}</b>{#if p.birthdate || p.country} <small>({[p.birthdate && `born ${day(p.birthdate)}`, p.country && land(p.country)].filter(Boolean).join(', ')})</small>{/if}. Is that someone you already have?</span>
    <div class="sug">{#each [...p.here.map(h => [String(h.id), `Yes, ${h.name}`]), ['new', `No, add ${p.name} as new`], ['no', 'Don’t add to this scene']] as [v, t] (v)}<button aria-pressed={who[p.id] === v} onclick={() => (who[p.id] = v)}>{t}</button>{/each}</div></div>{/each}
  {#if unclear.some(p => !who[p.id])}<small class="whois-wait">Answer {unclear.length === 1 ? 'this' : 'these'} to use this match.</small>{/if}
</div>
