/** Grain with one speck for each pixel of the screen, which no picture or filter in CSS can promise. Most specks are middling, so it is even. */
import { dice } from './backdrop'
const SIDE = 256
export function grain(root = document.documentElement) {
  const c = document.createElement('canvas'), g = (c.width = c.height = SIDE, c.getContext('2d')), r = dice(48)
  if (!g) return
  const tile = g.createImageData(SIDE, SIDE)
  for (let i = 3; i < tile.data.length; i += 4) tile.data[i] = Math.round((r() + r()) * 127)
  g.putImageData(tile, 0, 0); root.style.setProperty('--noise', `url(${c.toDataURL()})`)
  // The size changes with the zoom of the page, or on another screen.
  const size = () => root.style.setProperty('--speck', `${SIDE / Math.max(1, devicePixelRatio)}px`)
  size(); addEventListener('resize', size)
}
