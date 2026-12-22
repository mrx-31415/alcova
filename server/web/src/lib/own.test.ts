import { expect, it } from 'vitest'
import { unpack, withFile } from './own'
it('keeps the one theme earlier versions had, and nothing that is not a theme', () => {
  expect(unpack(null, 'file')).toEqual([{ id: 't1', text: 'file' }])
  expect(unpack(undefined)).toEqual([])
  expect(unpack('[]', 'file')).toEqual([])
  expect(unpack('{broken', null)).toEqual([])
  expect(unpack(JSON.stringify([{ id: 't1', text: 'a', more: 1 }, { id: 't1', text: 'twice' }, { id: 'x]{}', text: 'b' }, { id: 't2' }, null, 7]))).toEqual([{ id: 't1', text: 'a' }])
})
it('adds a theme, changes one in its place, and stops when there are very many', () => {
  const one = withFile([], 'a')!
  expect(one).toEqual({ id: 't1', list: [{ id: 't1', text: 'a' }] })
  const two = withFile(one.list, 'b')!
  expect(two.id).toBe('t2')
  expect(withFile(two.list, 'A', 't1')!.list).toEqual([{ id: 't1', text: 'A' }, { id: 't2', text: 'b' }])
  expect(withFile([{ id: 'other', text: '' }], 'c', 'gone')!.id).toBe('t1')
  expect(withFile(Array.from({ length: 60 }, (_, i) => ({ id: 't' + i, text: '' })), 'x')).toBeNull()
})
