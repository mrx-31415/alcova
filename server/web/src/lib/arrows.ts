/** Moving with the arrow keys of a remote control: to the nearest thing in that direction. */
export type Box = { left: number; top: number; right: number; bottom: number }
const WAYS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as const
export type Way = keyof typeof WAYS
export const isWay = (k: string): k is Way => k in WAYS
/** Which of the others is nearest, or -1. Something straight ahead beats something closer but to the side. */
export function nearest(from: Box, way: Way, others: Box[]): number {
  const [dx, dy] = WAYS[way], mid = (a: number, b: number) => (a + b) / 2
  let best = -1, least = Infinity
  others.forEach((o, i) => {
    const ahead = dx ? dx * (mid(o.left, o.right) - mid(from.left, from.right)) : dy * (mid(o.top, o.bottom) - mid(from.top, from.bottom))
    const gap = dx ? (dx > 0 ? o.left - from.right : from.left - o.right) : dy > 0 ? o.top - from.bottom : from.top - o.bottom
    if (ahead <= 1 || gap < -8) return
    const aside = dx ? Math.max(0, o.top - from.bottom, from.top - o.bottom) : Math.max(0, o.left - from.right, from.left - o.right)
    const off = Math.abs(dx ? mid(o.top, o.bottom) - mid(from.top, from.bottom) : o.left - from.left)
    const far = Math.max(0, gap) + aside * 4 + off * 0.2
    if (far < least) { least = far; best = i }
  })
  return best
}
/** Where a remote starts: the first scene if there is one, as that is what one came for. */
const first = (all: HTMLElement[]) => { const c = all.findIndex(x => x.matches('.card .cover')); return c >= 0 ? c : all.findIndex(x => x.matches('main a,main button')) }
export const television = () => /\bTV\b|AFT[A-Z]|BRAVIA|SMART-?TV|GoogleTV|Web0S|Tizen/i.test(navigator.userAgent)
export function followArrows() {
  addEventListener('keydown', e => {
    const a = document.activeElement as HTMLElement | null
    // A slider keeps left and right; up and down leave it, as on a remote they are the only way out.
    if (!isWay(e.key) || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || a?.matches('select') || (a?.matches('[role=slider],input[type=range]') && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'))) return
    if (a?.matches('input') && !a.matches('[type=checkbox]') && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) return
    // In the player the keys keep their meaning until one leaves it downwards.
    const player = document.querySelector('.player')
    const dialog = document.querySelector('dialog[open]:modal') ?? document.querySelector('dialog[open]')
    if (dialog ? !dialog.hasAttribute('data-arrow-dialog') : player && (!a || a === document.body) && e.key !== 'ArrowDown') return
    const all = [...(dialog ?? document).querySelectorAll<HTMLElement>('a[href],button,input,select,summary,.tpad')].filter(x => x !== a && x.checkVisibility({ visibilityProperty: true }) && !x.matches(':disabled') && !x.closest('[hidden]'))
    // Keep moving through a scrolling dialog body before jumping to its fixed footer.
    const body = dialog && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && a?.closest('.ebody')
    // Leaving the player leads to what is right below it, not to the first scene somewhere further down.
    const here = (a && a !== document.body ? a : dialog ?? player)?.getBoundingClientRect()
    const boxes = all.map(x => x.getBoundingClientRect())
    const inBody = body && here ? nearest(here, e.key, boxes.map((b, i) => body.contains(all[i]) ? b : here)) : -1
    const i = inBody >= 0 ? inBody : here ? nearest(here, e.key, boxes) : first(all)
    if (i < 0) return
    e.preventDefault(); all[i].focus({ preventScroll: true }); all[i].scrollIntoView({ block: 'center', inline: 'nearest' })
  })
}
