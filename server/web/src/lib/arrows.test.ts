import { afterEach, expect, it, vi } from 'vitest'
import { followArrows, isWay, nearest, television, type Box } from './arrows'

afterEach(() => vi.unstubAllGlobals())

it('moves to the nearest thing in a direction', () => {
  const at = (x: number, y: number): Box => ({ left: x, top: y, right: x + 10, bottom: y + 10 }), grid = [at(0, 0), at(20, 0), at(40, 0), at(0, 20), at(20, 20)]
  expect([nearest(grid[0], 'ArrowRight', grid), nearest(grid[0], 'ArrowDown', grid), nearest(grid[4], 'ArrowUp', grid), nearest(grid[4], 'ArrowLeft', grid), nearest(grid[0], 'ArrowLeft', grid)]).toEqual([1, 3, 1, 3, -1])
  expect([isWay('ArrowUp'), isWay('a')]).toEqual([true, false])
})

it('rejects large overlaps and prefers a straight path', () => {
  const from = { left: 0, top: 0, right: 20, bottom: 20 }
  const overlapping = { ...from, left: 8, right: 28 }
  const toTheSide = { left: 12, top: 40, right: 32, bottom: 60 }
  const straight = { ...from, left: 30, right: 50 }
  expect(nearest(from, 'ArrowRight', [overlapping, toTheSide, straight])).toBe(2)
  expect(nearest(from, 'ArrowRight', [overlapping])).toBe(-1)
})

it('recognizes TV user agents', () => {
  vi.stubGlobal('navigator', { userAgent: 'Mozilla/5.0 (SMART-TV; Linux; Tizen)' })
  expect(television()).toBe(true)
  vi.stubGlobal('navigator', { userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' })
  expect(television()).toBe(false)
})

function control(left: number, selectors: string[], { visible = true, hidden = false } = {}) {
  return {
    matches: (selector: string) => selectors.includes(selector),
    checkVisibility: () => visible,
    closest: (_selector?: string): { contains?: (x: unknown) => boolean } | null => hidden ? {} : null,
    getBoundingClientRect: () => ({ left, top: 20, right: left + 10, bottom: 30 }),
    focus: vi.fn(),
    scrollIntoView: vi.fn(),
  }
}

function remote() {
  const window = new EventTarget()
  const body = control(0, [])
  const page = {
    body,
    activeElement: body as typeof body | null,
    player: false,
    dialog: false,
    arrowDialog: false,
    dialogControls: [] as (typeof body)[],
    controls: [] as (typeof body)[],
    querySelector(selector: string) {
      if (selector === 'dialog[open]:modal') return null
      if (selector === 'dialog[open]' && this.dialog) return {
        hasAttribute: () => this.arrowDialog,
        querySelectorAll: () => this.dialogControls,
        getBoundingClientRect: () => ({ left: 0, top: 0, right: 100, bottom: 60 }),
      }
      return selector === '.player' && this.player ? { getBoundingClientRect: () => ({ left: 0, top: 0, right: 100, bottom: 60 }) } : null
    },
    querySelectorAll() { return this.controls },
  }
  vi.stubGlobal('addEventListener', window.addEventListener.bind(window))
  vi.stubGlobal('document', page)
  followArrows()
  return {
    page,
    press(key: string, properties = {}, prevented = false) {
      const event = Object.assign(new Event('keydown', { cancelable: true }), { key }, properties)
      if (prevented) event.preventDefault()
      return !window.dispatchEvent(event)
    },
  }
}

it('starts on a scene and skips controls that cannot take focus', () => {
  const { page, press } = remote()
  const menu = control(0, [])
  const button = control(20, ['main a,main button'])
  const scene = control(40, ['.card .cover'])
  page.controls = [
    menu, button, scene,
    control(21, [':disabled']),
    control(22, [], { visible: false }),
    control(23, [], { hidden: true }),
  ]

  expect(press('ArrowDown')).toBe(true)
  expect(scene.focus).toHaveBeenCalledWith({ preventScroll: true })
  expect(scene.scrollIntoView).toHaveBeenCalledWith({ block: 'center', inline: 'nearest' })

  page.activeElement = scene
  expect(press('ArrowLeft')).toBe(true)
  expect(button.focus).toHaveBeenCalledOnce()

  page.activeElement = null
  page.controls = [menu, button]
  expect(press('ArrowDown')).toBe(true)
  expect(button.focus).toHaveBeenCalledTimes(2)
  page.controls = [menu]
  expect(press('ArrowDown')).toBe(false)
  expect(menu.focus).not.toHaveBeenCalled()
})

it('leaves shortcuts and horizontal input controls to their owners', () => {
  const { page, press } = remote()
  const button = control(0, ['main a,main button'])
  page.controls = [button]

  expect(press('Enter')).toBe(false)
  expect(press('ArrowDown', {}, true)).toBe(true)
  for (const modifier of ['altKey', 'ctrlKey', 'metaKey']) {
    expect(press('ArrowDown', { [modifier]: true })).toBe(false)
  }

  page.activeElement = control(0, ['select'])
  expect(press('ArrowUp')).toBe(false)
  for (const selector of ['[role=slider],input[type=range]', 'input']) {
    page.activeElement = control(0, [selector])
    expect(press('ArrowLeft')).toBe(false)
    expect(press('ArrowRight')).toBe(false)
  }
  expect(button.focus).not.toHaveBeenCalled()

  page.activeElement = control(0, ['[role=slider],input[type=range]', 'input'])
  const below = control(0, [])
  page.controls = [below]
  below.getBoundingClientRect = () => ({ left: 0, top: 40, right: 10, bottom: 50 })
  expect(press('ArrowDown')).toBe(true)
  expect(below.focus).toHaveBeenCalledOnce()
})

it('leaves an open dialog or player alone until the viewer moves down from the player', () => {
  const { page, press } = remote()
  // The first scene of the page is further down than what is right below the player.
  const button = control(0, []), scene = control(0, ['.card .cover'])
  button.getBoundingClientRect = () => ({ left: 0, top: 70, right: 10, bottom: 80 }); scene.getBoundingClientRect = () => ({ left: 0, top: 300, right: 10, bottom: 310 })
  page.controls = [scene, button]
  page.dialog = true
  expect(press('ArrowDown')).toBe(false)
  page.dialog = false
  page.player = true
  page.activeElement = null
  expect(press('ArrowUp')).toBe(false)
  page.activeElement = page.body
  expect(press('ArrowRight')).toBe(false)
  expect(button.focus).not.toHaveBeenCalled()
  expect(press('ArrowDown')).toBe(true)
  expect(button.focus).toHaveBeenCalledOnce(); expect(scene.focus).not.toHaveBeenCalled()

  page.activeElement = control(20, [])
  expect(press('ArrowLeft')).toBe(true)
  expect(button.focus).toHaveBeenCalledTimes(2)
})

it('keeps arrows inside a dialog that opts in', () => {
  const { page, press } = remote()
  const outside = control(20, []), inside = control(40, [])
  page.dialog = page.arrowDialog = true
  page.activeElement = control(0, ['input', '[type=checkbox]'])
  page.controls = [outside]
  page.dialogControls = [inside]
  expect(press('ArrowRight')).toBe(true)
  expect(inside.focus).toHaveBeenCalledOnce()
  expect(outside.focus).not.toHaveBeenCalled()
  page.activeElement = page.body
  expect(press('ArrowRight')).toBe(false)

  const current = control(0, []), footer = control(0, []), next = control(0, [])
  const body = { contains: (x: unknown) => x === next }
  const inBody = { ...current, closest: (selector?: string) => selector === '.ebody' ? body : null }
  footer.getBoundingClientRect = () => ({ left: 0, top: 50, right: 10, bottom: 60 })
  next.getBoundingClientRect = () => ({ left: 0, top: 90, right: 10, bottom: 100 })
  page.activeElement = inBody
  page.dialogControls = [footer, next]
  expect(press('ArrowDown')).toBe(true)
  expect(next.focus).toHaveBeenCalledOnce()
  expect(footer.focus).not.toHaveBeenCalled()
  page.dialogControls = [footer]
  expect(press('ArrowDown')).toBe(true)
  expect(footer.focus).toHaveBeenCalledOnce()
})
