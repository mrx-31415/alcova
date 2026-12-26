import { describe, expect, test } from 'vitest'
import { findSettings, moved, PARTS, type Need } from './settings'
const ALL: Need[] = ['administrator', 'portraits', 'signing-in'], keys = (q: string, have = ALL) => findSettings(q, have).map(h => h.key)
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
  })
})

test('pages that moved are found by their old address', () => {
  expect(moved(['settings', 'log'])).toEqual(['settings', 'system', 'log'])
  expect(moved(['settings', 'access', 'ask'])).toEqual(['settings', 'system'])
  expect(moved(['settings', 'look', 'autoplay'])).toEqual(['settings', 'playback', 'autoplay'])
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
