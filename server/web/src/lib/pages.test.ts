import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from './api'
import { ask, forget, known } from './pages'

afterEach(() => { forget(); vi.restoreAllMocks(); vi.useRealTimers() })

describe('pages', () => {
  it('asks once when a link is pressed and the page opens a moment later', async () => {
    const get = vi.spyOn(api, 'get').mockResolvedValue({ id: 1 })
    await Promise.all([ask('/scenes/1'), ask('/scenes/1')])
    expect(get).toHaveBeenCalledTimes(1)
  })
  it('asks again after a few seconds, and shows the last answer meanwhile', async () => {
    vi.useFakeTimers()
    const get = vi.spyOn(api, 'get').mockResolvedValueOnce({ n: 1 }).mockResolvedValueOnce({ n: 2 })
    await ask('/tags/3')
    vi.advanceTimersByTime(5000)
    const again = ask('/tags/3')
    expect(known('/tags/3')).toEqual({ n: 1 })
    expect(await again).toEqual({ n: 2 })
    expect(get).toHaveBeenCalledTimes(2)
  })
  it('keeps nothing after a change', async () => {
    vi.spyOn(api, 'post').mockResolvedValue({ items: [], total: 0 })
    await ask('/scenes/query', { limit: 60 })
    forget()
    expect(known('/scenes/query', { limit: 60 })).toBeUndefined()
  })
  it('forgets a question that failed, so it is asked again', async () => {
    const get = vi.spyOn(api, 'get').mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce({ id: 2 })
    await expect(ask('/performers/2')).rejects.toThrow('offline')
    expect(await ask('/performers/2')).toEqual({ id: 2 })
    expect(get).toHaveBeenCalledTimes(2)
  })
})
