import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { api, on, Problem } from './api'
import { away, next } from './away'
const gone = () => new Response('', { status: 502 }), ok = (v: unknown) => new Response(JSON.stringify(v)), no = (status: number, code: string) => new Response(JSON.stringify({ error: { code, message: 'No' } }), { status })
let fetched: ReturnType<typeof vi.fn>, told: number[]
beforeEach(() => { vi.useFakeTimers(); fetched = vi.fn(); vi.stubGlobal('fetch', fetched); told = []; on.away = n => told.push(n) })
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); on.away = () => {} })

test('a server that is away is not one that says no', () => {
  const p = (status: number, code = 'unknown') => away(new Problem(status, code, '', null))
  expect([p(0, 'offline'), p(502), p(503), p(504), p(500), p(400), p(502, 'plugin_failed'), p(503, 'busy'), p(0, 'example'), away(new Error('x'))]).toEqual([true, true, true, true, false, false, false, false, false, false])
})
test('it is asked again quickly at first, and less often after a minute', () => {
  expect([0, 1, 2, 3, 31, 32, 999].map(next)).toEqual([500, 1000, 2000, 2000, 2000, 5000, 5000])
})
test('a question waits for the server, and only says so when that takes longer', async () => {
  fetched.mockImplementationOnce(async () => gone()).mockImplementationOnce(async () => ok(1))
  const quick = api.get('/tags'); await vi.runAllTimersAsync(); expect(await quick).toBe(1); expect(told).toEqual([])
  fetched.mockRejectedValueOnce(new TypeError('x')).mockImplementationOnce(async () => gone()).mockImplementationOnce(async () => gone()).mockImplementationOnce(async () => ok(2))
  const slow = api.post('/scenes/query', { limit: 1 }); await vi.runAllTimersAsync(); expect(await slow).toBe(2); expect(told).toEqual([1, 0]); expect(fetched).toHaveBeenCalledTimes(6)
})
test('what waits already is not asked twice', async () => {
  let back = false; fetched.mockImplementation(async () => back ? ok('here') : gone())
  const all = [1, 2, 3, 4, 5].map(() => api.get('/jobs')); await vi.advanceTimersByTimeAsync(3000)
  // Each once, then one for all of them: after 0.5 s, 1.5 s and 3.5 s.
  expect(fetched).toHaveBeenCalledTimes(7); back = true; await vi.runAllTimersAsync(); expect(await Promise.all(all)).toEqual(Array(5).fill('here')); expect(fetched).toHaveBeenCalledTimes(8)
})
test('a change is sent once, and so is what says so', async () => {
  fetched.mockImplementation(async () => gone())
  for (const f of [() => api.patch('/me', {}), () => api.post('/plugins/x/api/names', {}), () => api.delete('/tags/1'), () => api.get('/status', { retry: false })]) {
    fetched.mockClear(); await expect(f()).rejects.toThrow("The server can't be reached"); expect(fetched).toHaveBeenCalledTimes(1)
  }
  fetched.mockImplementationOnce(async () => gone()).mockImplementationOnce(async () => ok(3))
  const asked = api.post('/plugins/x/api/names', {}, { retry: true }); await vi.runAllTimersAsync(); expect(await asked).toBe(3)
})
test('what the server itself says is not asked again', async () => {
  for (const [status, code] of [[400, 'invalid'], [502, 'plugin_failed'], [503, 'busy']] as const) { fetched.mockClear(); fetched.mockImplementation(async () => no(status, code)); await expect(api.get('/tags')).rejects.toThrow('No'); expect(fetched).toHaveBeenCalledTimes(1) }
  // Also when it comes after waiting.
  fetched.mockImplementationOnce(async () => gone()).mockImplementation(async () => no(404, 'not_found'))
  const p = expect(api.get('/tags/9')).rejects.toThrow('No'); await vi.runAllTimersAsync(); await p
})
