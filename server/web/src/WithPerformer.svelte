<script lang="ts">
  import { CUPS, RANGES, type Choice, type RangeKey } from './lib/filter'
  import Chooser from './Chooser.svelte'
  import Fold from './Fold.svelte'
  /** What one performer of a scene has to be. The scenes are filtered by it, and what has such scenes. */
  let { into, pre = '' }: { into: { set: Choice; changed(): void }; /** What the keys of its chips start with */ pre?: string } = $props()
  const set = $derived(into.set), AGES: RangeKey[] = ['wage', 'wcm', 'wcup', 'whips']
  const n = $derived(set.chips.filter(c => c.kind.startsWith('w.')).length + AGES.filter(k => set.r[k]?.some(v => v !== '')).length)
  const put = (k: RangeKey, i: 0 | 1, v: string) => { const r: [string, string] = [...(set.r[k] ?? ['', ''])]; r[i] = v; set.r[k] = r; into.changed() }
  const names = (...l: string[]) => l.map(x => ({ id: x, name: x }))
</script>
{#snippet ranged(k: RangeKey, min: number, max: number)}<section><h4>{RANGES[k][0]}{RANGES[k][1] && `, ${RANGES[k][1].trim()}`}</h4><div class="two" data-edit={pre + k}>{#each ['From', 'To'] as l, i (l)}<input type="number" {min} {max} step="1" inputmode="numeric" placeholder={l} aria-label="{RANGES[k][0]} {l.toLowerCase()}" value={set.r[k]?.[i] ?? ''} onchange={e => put(k, i as 0 | 1, e.currentTarget.value)} />{/each}</div></section>{/snippet}
<Fold name="With a performer who is…" {n}>
  <p class="hint2">One and the same person fits all of this, with the age they had then.</p>
  {@render ranged('wage', 18, 99)}{@render ranged('wcm', 120, 220)}
  <section><h4>Cup</h4><div class="two" data-edit="{pre}wcup">{#each ['From', 'To'] as l, i (l)}<select aria-label="{RANGES.wcup[0]} {l.toLowerCase()}" value={set.r.wcup?.[i] ?? ''} onchange={e => put('wcup', i as 0 | 1, e.currentTarget.value)}><option value="">{l}</option>{#each CUPS as c, n (c)}<option value={String(n)}>{c}</option>{/each}</select>{/each}</div></section>
  {@render ranged('whips', 20, 70)}
  <Chooser kind="w.type" name="Breast type" items={names('Natural', 'Fake')} {into} {pre} />
  <Chooser kind="w.butt" name="Butt" items={names('Small', 'Medium', 'Large', 'Very large')} {into} {pre} />
  <Chooser kind="w.shape" name="Shape" items={names('Hourglass', 'Bottom hourglass', 'Top hourglass', 'Spoon', 'Triangle', 'Inverted triangle', 'Rectangle')} {into} {pre} />
</Fold>
