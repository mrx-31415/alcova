/** One thing that is done for whoever looks on, the way they would do it: a press, or a few letters. */
export type Act = {
  /** What is pressed */ tap: string | (() => HTMLElement | null | undefined)
  /** What is typed there instead */ type?: string
  /** It is fine if it isn't there, such as what is open already */ maybe?: boolean
  /** Only shown, for what the tour opens by itself */ show?: boolean
  /** Held instead of pressed, as for a preview */ hold?: boolean
} | { /** Gets the page ready, without anything to see */ run: () => void }
/** The first of these that shows. */
export const seen = (all: string) => [...document.querySelectorAll<HTMLElement>(all)].find(x => x.checkVisibility({ visibilityProperty: true }) && x.getBoundingClientRect().width) ?? null
export const found = (what: string | (() => HTMLElement | null | undefined)) => (typeof what === 'string' ? seen(what) : what() ?? null)
/** Puts text in a field as if it was typed. */
export function fill(at: string, text: string) { const x = seen(at) as HTMLInputElement | null; if (x && x.value !== text) { x.value = text; x.dispatchEvent(new Event('input', { bubbles: true })) } }
/** Plays the preview of a scene, or stops it, as a mouse on it would. */
export const over = (cover: HTMLElement | null, on = true) => { cover?.dispatchEvent(new PointerEvent(on ? 'pointerenter' : 'pointerleave', { pointerType: 'mouse' })) }
/** Opens a window. In help it doesn't shut out the rest, or what is said about it couldn't be pressed. */
export function show(box: HTMLDialogElement, help: boolean) {
  if (!help) { box.showModal(); return }
  box.popover = 'manual'; box.style.cssText = 'position:fixed;inset:0'; box.showPopover(); box.setAttribute('open', '')
}
/** Whether it stays where it is when the page scrolls. */
export function pinned(el: Element | null): boolean {
  for (let x = el; x; x = x.parentElement) if (x.matches('[popover]') || ['fixed', 'sticky'].includes(getComputedStyle(x).position)) return true
  return false
}
