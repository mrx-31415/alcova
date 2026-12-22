<script lang="ts">
  /** A colour picker in the page, so every move shows at once; the browser's own dialog only says what was picked once it closes on some systems. */
  let { value, label, set }: { value: string, label: string, set: (hex: string) => void } = $props()
  let h = $state(0), s = $state(0), v = $state(0), a = $state(1), last = '', hex = $state('')

  function toHsv(x: string): [number, number, number, number] {
    let c = x.slice(1)
    if (c.length <= 4) c = [...c].map(d => d + d).join('')
    const [r, g, b] = [0, 2, 4].map(i => parseInt(c.slice(i, i + 2), 16) / 255), al = c.length === 8 ? parseInt(c.slice(6), 16) / 255 : 1
    const mx = Math.max(r, g, b), d = mx - Math.min(r, g, b)
    const hue = !d ? h : mx === r ? ((g - b) / d + 6) % 6 * 60 : mx === g ? ((b - r) / d + 2) * 60 : ((r - g) / d + 4) * 60
    return [hue, mx ? d / mx : 0, mx, al]
  }
  function toHex(): string {
    const f = (n: number) => { const k = (n + h / 60) % 6; return v - v * s * Math.max(0, Math.min(k, 4 - k, 1)) }
    const two = (x: number) => Math.round(x * 255).toString(16).padStart(2, '0')
    return '#' + two(f(5)) + two(f(3)) + two(f(1)) + (a < 1 ? two(a) : '')
  }
  // Kept apart from the value, so grey keeps the hue it had while dragging.
  $effect.pre(() => { if (value !== last) { [h, s, v, a] = toHsv(value); last = value; hex = value } })
  function emit() { last = hex = toHex(); set(last) }

  const clamp = (x: number) => Math.min(1, Math.max(0, x))
  function drag(e: PointerEvent & { currentTarget: HTMLElement }) {
    const el = e.currentTarget, r = el.getBoundingClientRect()
    const at = (p: PointerEvent) => { s = clamp((p.clientX - r.left) / r.width); v = 1 - clamp((p.clientY - r.top) / r.height); emit() }
    try { el.setPointerCapture(e.pointerId) } catch { /* the drag still works while the pointer stays on the square */ }
    at(e)
    el.onpointermove = at; el.onpointerup = el.onpointercancel = () => { el.onpointermove = null }
  }
  function keys(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.02, d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }[e.key]
    if (!d) return
    e.preventDefault(); s = clamp(s + d[0]); v = clamp(v + d[1]); emit()
  }
  function typed(x: string) { hex = x; const t = x.trim().replace(/^#?/, '#').toLowerCase(); if (/^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(t)) { last = t; [h, s, v, a] = toHsv(t); set(t) } }
</script>

<div class="cpick" role="group" aria-label={label}>
  <div class="sv" style:--h={h} role="slider" tabindex="0" aria-label="{label}: colour" aria-valuetext="{Math.round(s * 100)}% colour, {Math.round(v * 100)}% light" aria-valuenow={Math.round(s * 100)} onpointerdown={drag} onkeydown={keys}><i style:left="{s * 100}%" style:top="{(1 - v) * 100}%"></i></div>
  <input class="hue" type="range" min="0" max="359" step="1" aria-label="{label}: hue" value={Math.round(h)} oninput={e => { h = +e.currentTarget.value; emit() }} />
  <input class="alpha" type="range" min="0" max="100" step="1" aria-label="{label}: see-through" style:--c={toHex().slice(0, 7)} value={Math.round(a * 100)} oninput={e => { a = +e.currentTarget.value / 100; emit() }} />
  <label class="fld"><span>Hex</span><input aria-label="{label}: hex" value={hex} spellcheck="false" maxlength="9" oninput={e => typed(e.currentTarget.value)} /></label>
</div>
