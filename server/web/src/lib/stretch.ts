/** Everything in a list from one to another, both included, whichever comes first. Only the other when the one isn't there. */
export function between(ids: number[], one: number | null, other: number): number[] {
  const a = one == null ? -1 : ids.indexOf(one), b = ids.indexOf(other)
  return a < 0 || b < 0 ? [other] : ids.slice(Math.min(a, b), Math.max(a, b) + 1)
}
/** Which parts to ask for, to get `count` of a list starting at number `from`, when an answer holds 500 at most. */
export function portions(from: number, count: number, total: number, most = 500): { offset: number; limit: number }[] {
  const out = [], end = Math.min(total, from - 1 + count)
  for (let offset = from - 1; offset < end; offset += most) out.push({ offset, limit: Math.min(most, end - offset) })
  return out
}
/** A finger that stays on a card, and doesn't scroll. The tap that would follow is swallowed. */
export function holds(on: () => boolean, held: (card: HTMLElement) => void, selector = '.card[data-id]') {
  return (box: HTMLElement) => {
    let wait = 0, id = -1, x = 0, y = 0, done = false
    const off = () => clearTimeout(wait)
    const down = (e: PointerEvent) => {
      off(); done = false
      const card = (e.target as Element).closest<HTMLElement>(selector)
      if (!on() || !card || !box.contains(card) || e.pointerType === 'mouse' || !e.isPrimary) return
      id = e.pointerId; x = e.clientX; y = e.clientY; wait = window.setTimeout(() => { done = true; held(card) }, 450)
    }
    // Browsers also tell of a mouse that isn't there, such as after scrolling.
    const move = (e: PointerEvent) => { if (e.pointerId === id && Math.hypot(e.clientX - x, e.clientY - y) > 10) off() }
    const click = (e: Event) => { if (done) { done = false; e.preventDefault(); e.stopPropagation() } }
    const menu = (e: Event) => { if (on()) e.preventDefault() }
    // Shift and a click would mark the text between, too.
    const mouse = (e: MouseEvent) => { if (on() && e.shiftKey) e.preventDefault() }
    const all: [string, EventListener][] = [['pointermove', move as EventListener], ['pointerup', off], ['pointercancel', off], ['contextmenu', menu], ['mousedown', mouse as EventListener]]
    for (const [k, f] of all) box.addEventListener(k, f)
    // Before the list hears of the tap. Where no tap followed, the next touch anywhere starts afresh.
    document.addEventListener('click', click, true); document.addEventListener('pointerdown', down, true)
    return () => { off(); for (const [k, f] of all) box.removeEventListener(k, f); document.removeEventListener('click', click, true); document.removeEventListener('pointerdown', down, true) }
  }
}
