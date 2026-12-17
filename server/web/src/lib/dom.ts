/** Small helpers for the player, which draws itself. */
type Props = Record<string, unknown>
export function el(tag: string, props: Props = {}, ...kids: unknown[]): HTMLElement {
  const e = document.createElement(tag)
  for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v as EventListener)
    else if (k === 'class') e.className = v as string
    else e.setAttribute(k, v === true ? '' : String(v))
  }
  e.append(...(kids.flat() as (Node | string)[]).filter(x => x != null && (x as unknown) !== false))
  return e
}
export function icon(name: string): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg', s = document.createElementNS(ns, 'svg'), u = document.createElementNS(ns, 'use')
  u.setAttribute('href', '#i-' + name)
  s.append(u)
  return s
}
