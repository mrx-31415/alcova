import { afterEach, expect, test, vi } from 'vitest'
import { api } from './api'
import { selection } from './selection.svelte'

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.useRealTimers() })

function click(id: number, shiftKey = false) {
  const closest = (selector: string) => selector === '.person[data-id]' ? { dataset: { id: String(id) } } : null
  return { target: { closest }, shiftKey, preventDefault() {}, stopPropagation() {} } as unknown as MouseEvent
}

test('a range follows the displayed order at the time of the second pick', () => {
  let items = [1, 2, 3, 4, 5].map(id => ({ id }))
  const picks = selection('performers', () => items, () => items.length, () => null)
  picks.state.choosing = true
  picks.pick(click(1))
  items = [2, 4, 1, 3, 5].map(id => ({ id }))
  picks.pick(click(5, true))
  expect(picks.state.picked).toEqual([1, 3, 5])
  picks.pick(click(2, true))
  expect(picks.state.picked).toEqual([1, 3, 5, 2, 4])
})

test('a hold selects before any click and does not swallow the next independent tap', () => {
  vi.useFakeTimers()
  const card = { dataset: { id: '4' } }
  const box = Object.assign(new EventTarget(), { contains: () => true })
  const document = Object.assign(new EventTarget(), { closest: (selector: string) => selector === '.person[data-id]' ? card : null })
  vi.stubGlobal('document', document); vi.stubGlobal('window', globalThis); vi.stubGlobal('navigator', {})
  const picks = selection('performers', () => [1, 2, 3, 4].map(id => ({ id })), () => 4, () => null)
  const detach = picks.held(box as unknown as HTMLElement)
  const down = () => document.dispatchEvent(Object.assign(new Event('pointerdown'), {
    pointerType: 'touch', isPrimary: true, pointerId: 1, clientX: 0, clientY: 0,
  }))
  try {
    picks.state.choosing = true
    picks.pick(click(1))
    down(); vi.advanceTimersByTime(450); box.dispatchEvent(new Event('pointerup'))
    expect(picks.state.picked).toEqual([1, 2, 3, 4])
    down(); box.dispatchEvent(new Event('pointerup'))
    expect(document.dispatchEvent(new Event('click', { cancelable: true }))).toBe(true)
    picks.pick(click(4))
    expect(picks.state.picked).toEqual([1, 2, 3])
  } finally { detach() }
})

test('Some requests successive pages, takes what is left and remembers where it stopped', async () => {
  const post = vi.spyOn(api, 'post')
    .mockResolvedValueOnce({ items: Array.from({ length: 500 }, (_, i) => ({ id: i + 2 })) })
    .mockResolvedValueOnce({ items: [{ id: 502 }, { id: 503 }] })
  let query = '{"sort":"name"}'
  const picks = selection('performers', () => [], () => 503, () => ({ query, turn: 1 }))
  const submit = new Event('submit', { cancelable: true }) as SubmitEvent
  picks.state.choosing = true
  picks.askSome()
  picks.state.from = 2; picks.state.count = 600
  await picks.take(submit)
  expect(post.mock.calls).toEqual([
    ['/performers/query', { sort: 'name', offset: 1, limit: 500 }],
    ['/performers/query', { sort: 'name', offset: 501, limit: 2 }],
  ])
  expect(picks.many).toBe(502)
  picks.askSome()
  expect(picks.state.from).toBe(504)
  await picks.take(submit)
  expect(picks.state.error).toBe('There are only 503')
  query = '{"sort":"scenes"}'
  picks.askSome()
  expect(picks.state.from).toBe(1)
  expect(picks.state.error).toBe('')
})
