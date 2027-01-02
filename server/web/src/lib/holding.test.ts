import { expect, test } from 'vitest'
import { keepHolds } from './holding'

test('a finger that holds something does not drag it, and a mouse still can', () => {
  const on = new EventTarget(); keepHolds(on)
  const drag = (pointerType: string) => { on.dispatchEvent(Object.assign(new Event('pointerdown'), { pointerType })); return on.dispatchEvent(new Event('dragstart', { cancelable: true })) }
  expect([drag('touch'), drag('mouse'), drag('touch')]).toEqual([false, true, false])
})
