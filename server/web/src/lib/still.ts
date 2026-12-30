/**
 * Keeps a panel that scrolls still while something above what one looks at grows or shrinks, such as a list that is counted again.
 * Browsers do this by themselves, but Safari jumps to the end when the panel becomes much shorter at once: what one is pressing slides away under the finger.
 * So this only does something where the browser left things in another place.
 * It also tells the browser how much the panel's heading covers. Without that, Safari puts a field one moves to with the keyboard behind it.
 */
export function still(side: HTMLElement) {
  const off = new AbortController(), on = (what: string, f: (e: Event) => void) => side.addEventListener(what, f, { capture: true, passive: true, signal: off.signal })
  let it: Element | null = null, was = 0, high = side.scrollHeight
  const top = (e: Element) => e.getBoundingClientRect().top - side.getBoundingClientRect().top
  // The heading stays at the top whatever happens below it, so it says nothing.
  const sticks = (e: Element) => { for (let x: Element | null = e; x && x !== side; x = x.parentElement) if (getComputedStyle(x).position === 'sticky') return true; return false }
  const fits = (e: Element | null) => !!e && e !== side && side.contains(e) && top(e) >= 0 && top(e) < side.clientHeight && !sticks(e)
  /** Remembers what one looks at: what was pressed or typed in, else what is in the middle. */
  const look = (e: Element | null = null) => {
    const r = side.getBoundingClientRect()
    it = [e, it, document.activeElement].find(fits) ?? document.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2).find(fits) ?? null
    if (it) was = top(it)
    high = side.scrollHeight
  }
  // With some room: Safari puts what gets the cursor a little higher than it is told.
  let covers = 0
  const pad = () => { const h = side.querySelector<HTMLElement>(':scope > .top')?.offsetHeight ?? 0; if (h !== covers) { covers = h; side.style.scrollPaddingTop = h + 16 + 'px' } }
  const keep = () => { pad(); if (it?.isConnected && side.scrollTop > 0) { const by = top(it) - was; if (Math.abs(by) >= 1) side.scrollTop += by } look() }
  // A panel that became too short for where it was scrolled also scrolls, without anyone doing it.
  on('scroll', () => (side.scrollHeight === high ? look() : keep())); for (const what of ['pointerdown', 'focusin']) on(what, e => look(e.target as Element))
  const sizes = new ResizeObserver(keep), all = () => { sizes.disconnect(); for (const c of side.children) sizes.observe(c) }
  // Right after a change, not with the next picture on the screen: on a slow device the finger is lifted in between.
  const parts = new MutationObserver(what => { keep(); if (what.some(w => w.target === side)) all() }); parts.observe(side, { childList: true, subtree: true }); all(); pad()
  return { destroy: () => { off.abort(); sizes.disconnect(); parts.disconnect() } }
}
