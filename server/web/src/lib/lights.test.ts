import { expect, it } from 'vitest'
import { clear, curtain, pace, strips } from './lights'
const c = curtain(700, { foot: 450, tall: 450, tilt: 40, fold: 1, much: 0.5 })
it('stands still at one time, and waves, folds and shines within bounds at any other', () => {
  expect(strips(c, 0.1, 5)).toEqual(strips(curtain(700, { foot: 450, tall: 450, tilt: 40, fold: 1, much: 0.5 }), 0.1, 5))
  let folded = 0
  for (const rays of [0, 0.1, 1]) for (let time = 0; time < 3000; time += 73) {
    const all = strips(c, rays, time)
    expect(all.filter(s => !(s.see >= 0 && s.see <= 1 && s.tall > 50 && Math.abs(s.y - 450) < 260))).toEqual([])
    if (all.some((s, i) => i && s.x < all[i - 1].x)) folded++
  }
  expect(folded).toBeGreaterThan(12)
})
it('never burns out where it folds', () => {
  for (let time = 0; time < 2000; time += 50) {
    const all = strips(c, 0.1, time), at = Array.from({ length: 80 }, (_, i) => all.reduce((sum, s) => sum + s.see * Math.max(0, 1 - Math.abs(s.x - i * 20) / 48), 0))
    expect(Math.max(...at)).toBeLessThan(2.4)
  }
})
it('moves far enough to be seen within seconds, and without jumps', () => {
  const far = (a: number, b: number) => { const p = strips(c, 0.1, a), q = strips(c, 0.1, b); return Math.max(...p.map((s, i) => Math.hypot(s.x - q[i].x, s.y - q[i].y))) }
  for (let t = 0; t < 200; t += 10) { expect(far(t, t + 3)).toBeGreaterThan(30); expect(far(t, t + 1 / 24)).toBeLessThan(5) }
})
it('draws less often on a slow device', () => { expect(pace(8)).toBe(40); expect(pace(16.7)).toBe(40); expect(pace(33)).toBe(92); expect(pace(900)).toBe(250) })
it('gives a colour some transparency, short or long', () => { expect(clear(' #82b1ff', 0.5)).toBe('#82b1ff80'); expect(clear('#fff', 0)).toBe('#ffffff00'); for (const odd of ['', 'rgb(130, 177, 255)', 'red']) expect(clear(odd, 1)).toBe('#00000000') })
