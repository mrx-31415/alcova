import { expect, it } from 'vitest'
import { shareAt, signed, unpack, withFile } from './own'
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
it('remembers which shared theme one is, until it is changed', () => {
  const got = withFile([], 'a', null, 'calm-sea')!
  expect(unpack(JSON.stringify(got.list))).toEqual([{ id: 't1', text: 'a', from: 'calm-sea' }])
  expect(withFile(got.list, 'b', 't1')!.list).toEqual([{ id: 't1', text: 'b' }])
  expect(unpack('[{"id":"t1","text":"a","from":"../x"}]')).toEqual([{ id: 't1', text: 'a' }])
})
it('writes who shared a theme into its file, once, and only at the top', () => {
  const file = 'alcova-theme = 1\nname = "Calm $1 Sea"\nby = "someone else"\n[dark]\nbg = "#000"\n'
  expect(signed(file, 'a"da')).toBe('alcova-theme = 1\nname = "Calm $1 Sea"\nby = "ada"\n[dark]\nbg = "#000"\n')
})
it('fills in the form that shares a theme', () => {
  const u = new URL(shareAt('Rock & roll', 'alcova-theme = 1\nname = "Rock & roll"\n'))
  expect(u.origin + u.pathname).toBe('https://github.com/mrx-31415/alcova-themes/issues/new')
  expect(Object.fromEntries(u.searchParams)).toEqual({ template: 'theme.yml', title: 'Theme: Rock & roll', theme: 'alcova-theme = 1\nname = "Rock & roll"' })
})
