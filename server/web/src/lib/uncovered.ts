/** Keeps what someone is asked about clear of the buttons that stay at the bottom, which are marked with `data-bar`. When the window is too low for
 * both, it gets smaller than its style says and the page moves up by as much as they cover. Again when a size changes, never as someone scrolls. */
export function uncovered(shot: HTMLElement) {
  /** The menu above, with some room. */
  const MENU = 84
  let looked = false
  const look = () => {
    const bar = document.querySelector('[data-bar]')
    if (!bar) return
    const b = bar.getBoundingClientRect(), under = parseFloat(getComputedStyle(bar).bottom) || 0
    shot.style.maxHeight = `${Math.max(80, window.innerHeight - under - b.height - MENU)}px`
    const over = shot.getBoundingClientRect().bottom + 6 - bar.getBoundingClientRect().top
    if (over > 0) window.scrollBy({ top: over, behavior: 'instant' })
    // Opened from further down a page, it may begin under the menu.
    else if (!looked) { const top = MENU - shot.getBoundingClientRect().top; if (top > 0) window.scrollBy({ top: -top, behavior: 'instant' }) }
    looked = true
  }
  const o = new ResizeObserver(look), bar = document.querySelector('[data-bar]')
  o.observe(shot); o.observe(document.documentElement); if (bar) o.observe(bar)
  window.addEventListener('resize', look)
  return () => { o.disconnect(); window.removeEventListener('resize', look) }
}
