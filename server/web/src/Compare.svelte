<script lang="ts">
  import { onMount, untrack } from 'svelte'
  /** Two versions of one picture. With a mouse a line between them follows it; a tap or a key changes from one to the other, with a wipe. */
  let { before, after, alt, small = false, fresh = false, old = false }: {
    before: string; after: string; alt: string
    /** In a grid: the line only while the mouse is over it */ small?: boolean
    /** It was just made: the new one wipes over the old one, once it is seen */ fresh?: boolean
    /** The old one is in use, so that is what shows at rest */ old?: boolean } = $props()
  const rest = $derived(old ? 100 : 0)
  // How much of the old one shows, from the left.
  let at = $state(untrack(() => (fresh ? 100 : rest))), glide = $state(false), box = $state<HTMLElement>(), img = $state<HTMLImageElement>()
  let wiping = untrack(() => fresh)
  const go = (to: number) => { glide = true; at = to }
  $effect(() => { const r = rest; untrack(() => { if (!wiping) go(r) }) })
  onMount(() => {
    if (!wiping) return
    let on = true
    const w = new IntersectionObserver(async es => {
      if (!es.some(e => e.isIntersecting)) return
      w.disconnect()
      // One that takes long is shown all the same: some browsers never say that it is there.
      await Promise.race([img?.decode().catch(() => {}), new Promise(r => setTimeout(r, 3000))])
      setTimeout(() => { if (on && wiping) { wiping = false; go(rest) } }, 250)
    }, { threshold: 0.4 })
    w.observe(box!)
    return () => { on = false; w.disconnect() }
  })
  // Safari may say of a tap that a mouse did it, so what the device has counts too.
  const mouse = (e: PointerEvent) => e.pointerType === 'mouse' && matchMedia('(hover: hover)').matches
  const move = (e: PointerEvent) => { if (!mouse(e)) return; wiping = false; glide = false; const r = box!.getBoundingClientRect(); at = Math.min(100, Math.max(0, ((e.clientX - r.left) / r.width) * 100)) }
  const flip = () => { wiping = false; go(at > 50 ? 0 : 100) }
  function key(e: KeyboardEvent) {
    if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); flip(); return }
    const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
    if (!by || small) return // In a grid the arrows go to the next one, as on a television.
    e.preventDefault(); e.stopPropagation(); wiping = false; glide = false; at = Math.min(100, Math.max(0, at + by))
  }
</script>
<div class="cmp" class:small class:glide style:--at="{at}%" bind:this={box} role="slider" tabindex="0" aria-label="Compare {alt}: how much of the original shows" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(at)}
  aria-valuetext={at > 99 ? 'Original' : at < 1 ? 'Sharper' : `${Math.round(at)} percent original`} onkeydown={key} onpointermove={move} onpointerleave={e => { if (mouse(e)) go(rest) }}
  onclick={e => { if (!mouse(e as unknown as PointerEvent)) flip() }}>
  <img src={after} alt="" draggable="false" loading={fresh ? 'eager' : 'lazy'} bind:this={img} /><img class="old" src={before} alt="" draggable="false" loading="lazy" /><i class="ln" class:gone={at <= 0 || at >= 100}></i>
  <span class="lab" class:gone={at <= (small ? 50 : 12)}>Original</span><span class="lab new" class:gone={at > (small ? 50 : 88)}>Sharper</span>
</div>
