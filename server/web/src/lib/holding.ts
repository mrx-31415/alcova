/** Holding a finger on a picture or link makes Android pick it up, to drop it somewhere. Then the page hears that the touch
 *  is over, and what holding does in Alcova, such as playing a preview, would stop as it begins. A mouse can still drag. */
export function keepHolds(on: EventTarget = window) {
  let touch = false
  on.addEventListener('pointerdown', e => { touch = (e as PointerEvent).pointerType === 'touch' }, { capture: true })
  on.addEventListener('dragstart', e => { if (touch) e.preventDefault() }, { capture: true })
}
