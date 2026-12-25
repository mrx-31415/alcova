/** Cards that aren't in sight aren't laid out, and the page counts with a guess of their height. When the guess is off, the
 *  page grows while someone scrolls, and in a browser that doesn't make up for it, what is under the finger moves away.
 *  So the guess is what the cards of this very list turn out to be, in any layout, size and window. */
const drawn = (c: HTMLElement) => (c.firstElementChild as HTMLElement | null)?.checkVisibility?.({ contentVisibilityAuto: true }) ?? true
export function steady(list: HTMLElement) {
  let last = 0, soon = 0
  const look = () => {
    // The first can be larger than the others.
    const some = [...list.querySelectorAll<HTMLElement>('.card,.person')].slice(1, 9).filter(drawn).map(c => c.offsetHeight).filter(h => h > 0).sort((a, b) => a - b)
    const h = some[some.length >> 1]
    if (h && Math.abs(h - last) > 2) { last = h; list.style.setProperty('--guess', h + 'px') }
  }
  const o = new ResizeObserver(() => { cancelAnimationFrame(soon); soon = requestAnimationFrame(look) }); o.observe(list)
  return () => { cancelAnimationFrame(soon); o.disconnect() }
}
