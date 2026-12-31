import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Problem } from './api'
import { keep, saving } from './saving.svelte'

beforeEach(() => { vi.useFakeTimers() })
afterEach(async () => { saving.close(); await vi.runAllTimersAsync(); vi.useRealTimers() })
const busy = () => new Problem(503, 'busy', 'The server is busy', null)
const one = (send: (v: number) => Promise<unknown>, now: number, back = vi.fn()) => ({ key: 'a', name: 'Your rating', was: 0, now, send, back })

it('says nothing about what is quick, and shows what takes a moment long enough to read', async () => {
  void saving.during(new Promise(r => setTimeout(r, 200))); await vi.advanceTimersByTimeAsync(250); expect(saving.slow).toBe(0)
  void saving.during(new Promise(r => setTimeout(r, 310))); await vi.advanceTimersByTimeAsync(305); expect(saving.slow).toBe(1)
  await vi.advanceTimersByTimeAsync(300); expect(saving.slow).toBe(1); await vi.advanceTimersByTimeAsync(300); expect(saving.slow).toBe(0)
})
it('asks a busy server again without a word', async () => {
  const send = vi.fn().mockRejectedValueOnce(busy()).mockRejectedValueOnce(busy()).mockResolvedValue(null), o = one(send, 5)
  const done = keep(o); await vi.runAllTimersAsync(); await done
  expect(send).toHaveBeenCalledTimes(3); expect(o.back).not.toHaveBeenCalled(); expect(saving.wrong).toBe('')
})
it('the last of a few presses counts, one request at a time', async () => {
  const sent: number[] = []; let now = 0, most = 0
  const send = async (v: number) => { most = Math.max(most, ++now); await new Promise(r => setTimeout(r, 100)); now--; sent.push(v) }
  for (const v of [1, 2, 3]) void keep(one(send, v))
  await vi.runAllTimersAsync(); expect(sent).toEqual([1, 3]); expect(most).toBe(1)
})
it('puts back what is saved and says why, when it can’t be saved', async () => {
  const send = vi.fn().mockResolvedValueOnce(null).mockRejectedValue(new Problem(403, 'forbidden', 'Not with this key', null)), first = one(send, 4), then = one(send, 7)
  void keep(first); void keep(then); await vi.advanceTimersByTimeAsync(10)
  expect(then.back).toHaveBeenCalledWith(4); expect(first.back).not.toHaveBeenCalled(); expect(send).toHaveBeenCalledTimes(2)
  expect(saving.wrong).toBe('Your rating couldn’t be saved. Not with this key'); await vi.advanceTimersByTimeAsync(8001); expect(saving.wrong).toBe('')
})
it('gives up on a server that stays busy', async () => {
  const send = vi.fn().mockRejectedValue(busy()), o = one(send, 5); void keep(o); await vi.advanceTimersByTimeAsync(12000)
  expect(send).toHaveBeenCalledTimes(5); expect(o.back).toHaveBeenCalledWith(0)
})
