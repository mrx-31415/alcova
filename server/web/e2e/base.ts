import { test as plain, expect, type Page } from '@playwright/test'
export { expect }
const PARTS = ['Tags', 'Moment tags', 'Performers', 'Studios', 'Folders', 'Collections', 'With a performer who is…', 'Scene', 'Video', 'Watched and rated', 'Custom fields', 'The moment', 'Details missing',
  'Who', 'Their scenes', 'Tags of the scene', 'Favourites and rating', 'Category', 'Place in the tree', 'How much it is used', 'How many scenes', 'Other names']
/** Every test also fails on an error in the page, or if anything is asked from another site. */
export const test = plain.extend<{ watched: void }>({
  watched: [async ({ page, baseURL }, use) => {
    const wrong: string[] = []
    // WebKit reports a request to our own server that a reload cut off as an "access control" error. Other sites are caught below.
    const cutOff = (m: string) => m.includes(new URL(baseURL!).host + '/api/v1/') && m.endsWith('due to access control checks.')
    page.on('pageerror', e => { if (!cutOff(e.message)) wrong.push('error in the page: ' + e.message) })
    page.on('console', m => { if (m.type() === 'error' && /Content.Security.Policy/i.test(m.text())) wrong.push('refused by the page rules: ' + m.text()) })
    page.on('request', r => { if (/^(https?|wss?):/.test(r.url()) && !r.url().startsWith(baseURL!)) wrong.push('asked another site: ' + r.url()) })
    // The parts of the filter panel start as one line each. Here they are open, as most tests are about what is in them.
    await page.addInitScript(l => { localStorage['alcova-open'] ??= l }, JSON.stringify(PARTS))
    await use()
    expect(wrong).toEqual([])
  }, { auto: true }],
})
/** The number beside the title. It has to settle, as results come in while typing. */
export const total = (page: Page) => page.locator('#main .head h1 .n').first()
export async function open(page: Page, at = '/') { await page.goto(at); await expect(page.locator('#main .card').first()).toBeVisible() }
export const phone = (page: Page) => page.viewportSize()!.width <= 760
export async function filters(page: Page) { if (page.viewportSize()!.width < 1080) { await page.locator(phone(page) ? '#dfilter' : '#filter').click(); await expect(page.locator('#side h2')).toBeInViewport() } }
export async function closeFilters(page: Page) { if (page.viewportSize()!.width < 1080) await page.locator('#side .x').click() }
export const noSideScroll = async (page: Page) => expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
