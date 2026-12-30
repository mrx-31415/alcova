import type { Schemas } from './api'
import { bytes, num } from './format'
/** What the copy, or a sync, does now. */
export const PHASES: Record<string, string> = { 'backing up': 'Stash prepares its database', downloading: 'Downloading Stash’s database', sending: 'Sending changes to Stash', reading: 'Reading Stash', tags: 'Reading tags', studios: 'Reading studios', performers: 'Reading performers', scenes: 'Reading scenes', pictures: 'Reading pictures', checking: 'Checking every value', saving: 'Saving the library', finishing: 'Finishing' }
export const far = (c: Schemas['Copying']) => (c.of ? Math.min(c.done / c.of, 1) : null)
/** How far it is, or for how long it has been going when that can't be told. */
export const reach = (c: Schemas['Copying'], now: number) => {
  if (c.of) return c.phase === 'downloading' ? `${bytes(c.done)} of ${bytes(c.of)}` : `${num(c.done)} of ${num(c.of)}`
  const s = Math.round(now / 1000 - (c.since ?? 0))
  return c.since && s >= 5 ? `${s < 60 ? `${s} seconds` : s < 120 ? 'a minute' : `${Math.floor(s / 60)} minutes`} so far` : ''
}
/** What happens when, for each way of living with Stash. */
export type Then = Schemas['Then']
export const WAYS: { id: Then; icon: string; name: string; says: string; when: [string, string][]; short: string }[] = [
  { id: 'follow', icon: 'down', name: 'Keep Alcova up to date', says: 'Use Stash as before, and try Alcova beside it.', short: 'Kept up to date from Stash, every hour',
    when: [['You change something in Stash', 'It shows up here within the hour'], ['You change something here', 'It stays here. Stash isn’t touched'], ['Both changed the same thing', 'Nothing is overwritten. You choose which to keep'], ['You delete something in Stash', 'It stays here, marked, until you delete it']] },
  { id: 'both', icon: 'sort', name: 'Sync both ways', says: 'Use whichever you like. Changes go both ways.', short: 'In sync both ways with Stash, every hour',
    when: [['You change something in Stash', 'It shows up here within the hour'], ['You change something here', 'It goes to Stash too, within the hour'], ['Both changed the same thing', 'Nothing is overwritten. You choose which to keep'], ['You delete something', 'It is only gone where you deleted it']] },
  { id: 'move', icon: 'out', name: 'Move over for good', says: 'Alcova stands on its own. Stash carries on beside it.', short: 'Copied from Stash, and on its own from then on',
    when: [['Your library', 'All of it is copied, with covers and photos'], ['Afterwards', 'Alcova no longer depends on Stash, and the two stop exchanging changes'], ['Stash itself', 'Keeps working as before, side by side with Alcova'], ['If you change your mind', 'You can connect the same Stash again']] },
]
