import { describe, expect, test } from 'vitest'
import type { Schemas } from './api'
import { rows } from './plugins'
import { findSettings, moved, named, PARTS, type Need } from './settings'
const ALL: Need[] = ['administrator', 'portraits', 'lists', 'signing-in', 'app'], keys = (q: string, have = ALL) => findSettings(q, have).map(h => h.key)
const pages = Object.values(import.meta.glob('../*.svelte', { query: '?raw', import: 'default', eager: true })) as string[]
const sections = PARTS.flatMap(p => p.sections)

describe('finding a setting', () => {
  test('by its name, its help or what else it is called', () => {
    expect(keys('dark')[0]).toBe('look/colours')
    expect(keys('cpu')).toEqual(['work/power'])
    expect(keys('password').slice(0, 2)).toEqual(['account/password', 'system/ask'])
    expect(keys('scan')).toContain('libraries/check')
    expect(keys('  ONLY  nïght ')).toEqual(['work/night'])
  })
  test('names come before other words, and the middle of a name counts too', () => {
    expect(keys('theme')[0]).toBe('look/theme')
    expect(keys('drop')).toEqual(['look/backdrop'])
  })
  test('every word has to fit, and the section can supply some of them', () => {
    expect(keys('night banana')).toEqual([])
    expect(keys('background pause')).toEqual(['work/pause'])
    expect(keys('stash')).not.toContain('libraries/check')
    expect(keys('metadata')).toEqual(['metadata'])
  })
  test('nothing typed finds nothing', () => { expect(keys('')).toEqual([]); expect(keys(' - ')).toEqual([]) })
  test('says where it is and links to it', () => {
    expect(findSettings('only at night', ALL)[0]).toEqual({ key: 'work/night', name: 'Only at night', under: 'Background work', href: '#/settings/work/night' })
    expect(findSettings('plugins', ALL)[0]).toEqual({ key: 'plugins', name: 'Plugins', under: 'Server', href: '#/settings/plugins' })
    expect(keys('sfw mode').filter(k => k.startsWith('sfw')).slice(0, 2)).toEqual(['sfw', 'sfw/start'])
  })
  test('plugins that are here and their settings, for who may change them', () => {
    const plugged = [{ id: 'auto-seek', name: 'Auto Seek', words: 'A timeline of a video', settings: [{ id: 'auto-seek.look_every', name: 'Look every', words: 'Closer shows more 1 second' }, { id: 'auto-seek.model', name: 'Model', words: 'Larger ones find more' }] }]
    const find = (q: string, have = ALL) => findSettings(q, have, plugged).map(h => h.key)
    for (const q of ['auto seek', 'autoseek', 'Auto-Seek', 'seek']) expect(find(q)[0]).toBe('plugins/auto-seek')
    expect(find('timeline')).toContain('plugins/auto-seek')
    expect(findSettings('look every', ALL, plugged)[0]).toEqual({ key: 'plugins/auto-seek.look_every', name: 'Look every', under: 'Auto Seek', href: '#/settings/plugins/auto-seek.look_every' })
    expect(find('autoseek model')).toEqual(['plugins/auto-seek.model'])
    expect(find('auto seek', [])).toEqual([])
  })
  test('only what someone can open', () => {
    expect(keys('night', [])).toEqual(['look/colours'])
    expect(keys('plugins', [])).toEqual([])
    expect(keys('moving portraits', [])).toEqual([])
    expect(keys('sign out', [])).not.toContain('account/sign-out')
    expect(keys('sign out')[0]).toBe('account/sign-out')
    expect(keys('pattern lock')).toEqual(['system/lock'])
    expect(keys('pattern lock', ['administrator'])).toEqual([])
    // In the phone app everyone has the part of System that is about it.
    expect(keys('pattern lock', ['app'])).toEqual(['system/lock'])
    for (const q of ['config', 'log', 'ask for a password']) expect(keys(q, ['app']).filter(k => k.startsWith('system'))).toEqual([])
  })
})

test('other things are found by every word of their name, or what else they are called', () => {
  const all = [{ name: 'Rainy days' }, { name: 'Rain' }, { name: 'Health', words: 'missing rain' }]
  expect(named('rain', all).map(x => x.name)).toEqual(['Rain', 'Rainy days', 'Health'])
  expect(named('days rainy', all).map(x => x.name)).toEqual(['Rainy days'])
  expect(named('days sun', all)).toEqual([]); expect(named(' ', all)).toEqual([])
})

test('every row of a plugin can be found, and is on the page', () => {
  const plugin = (adds: string[], state = 'on') => ({ id: 'finder', state, asks: { adds, reads: [], store: 0, sites: [], gpu: false } }) as unknown as Schemas['Plugin']
  const ids = (p: Schemas['Plugin']) => rows(p).map(r => r.id.replace('finder..', '')), page = pages.join('\n')
  expect(ids(plugin(['moments']))).toEqual(['new', 'keep', 'many', 'where', 'words', 'may'])
  expect(ids(plugin(['moments'], 'off'))).toEqual(['new', 'keep', 'many', 'where'])
  expect(ids(plugin(['portrait-clip']))).toEqual(['who', 'most', 'where', 'may'])
  expect(ids(plugin(['recommendations']))).toEqual(['may'])
  expect(rows({ id: 'broken', state: 'off' } as unknown as Schemas['Plugin'])).toEqual([])
  for (const r of rows(plugin(['moments', 'portrait-clip']))) expect(page.includes(`id="s-{p.id}..${r.id.split('..')[1]}"><`) || page.includes(`id="s-{p.id}..${r.id.split('..')[1]}" open`) || page.includes(`id="s-{id}..${r.id.split('..')[1]}"`), r.id).toBe(true)
})

test('pages that moved are found by their old address', () => {
  expect(moved(['settings', 'log'])).toEqual(['settings', 'system', 'log'])
  expect(moved(['settings', 'access', 'ask'])).toEqual(['settings', 'system'])
  expect(moved(['settings', 'look', 'autoplay'])).toEqual(['settings', 'playback', 'autoplay'])
  expect(moved(['settings', 'account', 'genders'])).toEqual(['settings', 'taste', 'genders'])
  expect(moved(['moods', '3'])).toEqual(['settings', 'moods', '3'])
  for (const right of [['settings'], ['settings', 'look'], ['settings', 'look', 'theme'], ['settings', 'system', 'log'], ['people']]) expect(moved(right)).toBeNull()
})

test('sections and settings have names of their own, and every row is on a page', () => {
  expect(new Set(sections.map(s => s.id)).size).toBe(sections.length)
  const all = pages.join('\n')
  for (const s of sections) {
    expect(new Set(s.settings.map(x => x.id)).size, s.id).toBe(s.settings.length)
    for (const x of s.settings) expect(all.includes(`id="s-${x.id}"`) || new RegExp(`(flip|pick|seg)\\('${x.id}'`).test(all), `${s.id}/${x.id}`).toBe(true)
  }
})
