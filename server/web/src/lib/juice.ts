/** Small celebrations over the page. They say nothing that isn't said elsewhere, and are left out for those who want less motion. */
const less = matchMedia('(prefers-reduced-motion: reduce)'), COLOURS = ['--accent', '--accent2', '--accent3', '--good']
type At = { x: number; y: number }
export const middle = (e: Element | null | undefined): At | null => { const b = e?.getBoundingClientRect(); return b?.width ? { x: b.left + b.width / 2, y: b.top + b.height / 2 } : null }
function piece(at: At, style: Partial<CSSStyleDeclaration>, frames: Keyframe[], how: KeyframeAnimationOptions) {
  const e = document.createElement('span'); e.setAttribute('aria-hidden', 'true')
  Object.assign(e.style, { position: 'fixed', zIndex: '40', left: `${at.x}px`, top: `${at.y}px`, pointerEvents: 'none', ...style })
  document.body.append(e); const a = e.animate(frames, { fill: 'both', ...how }); a.onfinish = a.oncancel = () => e.remove()
}
const able = () => !less.matches && !document.hidden && !!Element.prototype.animate, colour = (i: number) => `var(${COLOURS[i % COLOURS.length]})`
/** Falls out of one place in all directions. */
export function confetti(at: At | null, n = 60, wide = 240) {
  if (!at || !able()) return
  for (let i = 0; i < n; i++) {
    const a = (Math.PI * 2 * i) / n + Math.random() * 0.4, d = wide * (0.3 + Math.random() * 0.7), x = Math.cos(a) * d, y = Math.sin(a) * d * 0.8 - wide * 0.25, r = Math.random() * 900 - 450
    piece(at, { width: '7px', height: '11px', borderRadius: '2px', background: colour(i) }, [{ transform: 'translate(-50%,-50%)', opacity: 1 }, { transform: `translate(${x}px,${y}px) rotate(${r / 2}deg)`, opacity: 1, offset: 0.55, easing: 'ease-in' }, { transform: `translate(${x * 1.15}px,${y + wide * 0.6}px) rotate(${r}deg)`, opacity: 0 }], { duration: 1100 + Math.random() * 500, delay: Math.random() * 90, easing: 'cubic-bezier(.15,.7,.4,1)' })
  }
}
/** Sparks on their way from one place to another. */
export function sparks(from: At | null, to: At | null, n = 9) {
  if (!from || !to || !able()) return
  const dx = to.x - from.x, dy = to.y - from.y
  for (let i = 0; i < n; i++) {
    const s = (Math.random() - 0.5) * 150, t = (Math.random() - 0.5) * 150
    piece(from, { width: '6px', height: '6px', margin: '-3px 0 0 -3px', borderRadius: '50%', background: 'var(--good)', boxShadow: '0 0 8px 2px var(--good)' }, [{ transform: 'scale(.4)', opacity: 0 }, { transform: `translate(${dx * 0.25 + s}px,${dy * 0.25 + t}px) scale(1.4)`, opacity: 1, offset: 0.35 }, { transform: `translate(${dx}px,${dy}px) scale(.6)`, opacity: 1, offset: 0.95 }, { transform: `translate(${dx}px,${dy}px) scale(0)`, opacity: 0 }], { duration: 480 + Math.random() * 160, delay: i * 14, easing: 'cubic-bezier(.45,0,.6,1)' })
  }
}
/** A ring and stars out of a small place. */
export function burst(at: At | null, n = 16) {
  if (!at || !able()) return
  piece(at, { width: '12px', height: '12px', margin: '-6px 0 0 -6px', borderRadius: '50%', border: '2px solid var(--good)' }, [{ transform: 'scale(.5)', opacity: 1 }, { transform: 'scale(6)', opacity: 0 }], { duration: 650, easing: 'ease-out' })
  for (let i = 0; i < n; i++) { const a = (Math.PI * 2 * i) / n, d = 26 + Math.random() * 40; piece(at, { width: '5px', height: '5px', margin: '-2.5px 0 0 -2.5px', borderRadius: '50%', background: i % 3 ? 'var(--good)' : 'var(--accent3)' }, [{ transform: 'none', opacity: 1 }, { transform: `translate(${Math.cos(a) * d}px,${Math.sin(a) * d}px) scale(.2)`, opacity: 0 }], { duration: 600 + Math.random() * 250, easing: 'cubic-bezier(.1,.7,.3,1)' }) }
}
/** A word that comes up large for a moment. The page says the same in small. */
export function shout(text: string) {
  if (!able()) return
  const at = { x: innerWidth / 2, y: innerHeight * 0.4 }
  piece(at, { font: '800 clamp(34px, 7vw, 76px)/1 inherit', fontSize: 'clamp(34px, 7vw, 76px)', fontWeight: '800', color: 'var(--accent)', textShadow: '0 4px 30px #000c, 0 0 2px #000', whiteSpace: 'nowrap' }, [{ transform: 'translate(-50%,-50%) scale(.5)', opacity: 0 }, { transform: 'translate(-50%,-50%) scale(1.08)', opacity: 1, offset: 0.22 }, { transform: 'translate(-50%,-50%) scale(1)', opacity: 1, offset: 0.7 }, { transform: 'translate(-50%,-70%) scale(1)', opacity: 0 }], { duration: 950, easing: 'ease-out' })
  ;(document.body.lastElementChild as HTMLElement).textContent = text
}
