/** What the page of an exam says, from what the plugin answers. The requests are described in docs/v1/plugin-screens.md. */
import { num } from './format'

export type Run = { run: number; state: string; done: number; total: number; /** Why it waits or stopped, in a word */ note: string; /** Whether the vision model may check what it finds: few-checks, available or selected */ hybrid?: string; answers?: { yes: number; no: number; lookalike?: number; minimum: number; short: string } }
export type Round = { round: number; run: number; state: string; done: number; total: number }
export type Shot = { item: number; scene: number; at: number }
export type Result = { verdict: string; judged: number; /** The part that was right where it was sure */ precision?: number; low: number; high: number; /** The part of all it would find */ recall?: number; /** Scenes where it is sure */ sure?: number; /** Scenes the vision model couldn't look at, so they don't count */ excluded?: number; bands: { band: string; yes: number; no: number; unsure: number }[] }

/** What it does while it learns, in order. */
export const STEPS = [['sample', 'Choosing pictures'], ['measure', 'Comparing the vision model with your answers'], ['label', 'Having the vision model look at more pictures'], ['fit', 'Learning'], ['check', 'Finding out when it can be sure']] as const
export const ENDED = ['ready', 'blocked', 'cancelled']
export const learns = (r: Run | undefined) => !!r && !ENDED.includes(r.state)
/** How long until the page looks again how far it is, in ms. */
export const pause = (r: Run) => (r.note === 'waiting' ? 5000 : 2000)
export const LEAVE = 'You can close this page, it goes on. The Work page shows how far it is.'
export const PAUSED = 'Background work is paused, so this waits until you turn it on again.'
export const last = <T extends object>(all: T[], by: keyof T): T | undefined => all.reduce<T | undefined>((a, b) => (!a || b[by] > a[by] ? b : a), undefined)

export function short(a: NonNullable<Run['answers']>): string {
  const no = a.no + (a.lookalike ?? 0), more = (n: number, w: string) => `${Math.max(0, a.minimum - n)} more ${w}`
  return `You said yes to ${a.yes} and no to ${no} pictures it can learn from. It needs ${a.short === 'both' ? `${more(a.yes, 'yes')} and ${more(no, 'no')}` : a.short === 'yes' ? more(a.yes, 'yes') : more(no, 'no')}.`
}
const WHY: Record<string, string> = {
  answers: 'It needs more of your answers first.', vectors: 'Some pictures aren’t in the visual index yet. Index your videos, then try again.', studios: 'There aren’t enough studios to learn from some and be examined on others.',
  model: 'The vision model is off or was changed. Turn it on, then start again.', labels: 'The vision model gets this wrong too often to learn from. More of your answers help, or a clearer description.',
  limit: 'It never got sure enough. More answers help, above all no to what is easily taken for it.', changed: 'Something it learned from was changed meanwhile. Start again.',
}
export const why = (r: Run) => (r.note === 'answers' && r.answers && r.answers.short !== 'none' ? short(r.answers) : (WHY[r.note] ?? 'It couldn’t go on.'))

const hundred = (n: number) => `${Math.round(n * 100)}%`
export const VERDICTS: Record<string, string> = { pass: 'Passed', fail: 'Not passed', unknown: 'Can’t tell yet' }
/** Why there is no exam, for a round that ended before anyone was asked. */
export const NONE: Record<string, (r: Round) => [string, string]> = {
  short: () => ['There aren’t enough pictures left', 'Every exam needs pictures you didn’t judge before. There are too few of them.'],
  'few-sure': r => ['It isn’t sure often enough yet', `Among the videos set aside for exams it is sure about ${r.total ? `only ${num(r.total)}` : 'none'}. An exam couldn’t tell whether it is right. More of your answers help, above all about what is easily taken for it.`],
}
export const FEW = 'The vision model couldn’t help to check what it finds: too few of your answers were set aside for that. More answers to this, yes and no, make it possible.'
/** An exam's result in a few sentences: what was right, how certain that is, and how much it finds. */
export function told(r: Result): string[] {
  const s = r.bands.find(b => b.band === 'sure'), yes = s?.yes ?? 0, n = yes + (s?.no ?? 0)
  return [
    n ? `Where it was sure, it was right in ${yes} of ${n} pictures.` : 'There was no picture where it was sure.',
    ...(n && r.precision != null ? [`Over all your videos that is about ${hundred(r.precision)}, likely between ${hundred(r.low)} and ${hundred(r.high)}. It passes from 80%.`] : []),
    ...(n && r.recall != null ? [r.recall < 0.005 ? 'It finds less than 1% of what is there.' : `It finds about ${hundred(r.recall)} of what is there.`] : []),
    ...(r.sure ? [`It is sure about ${num(r.sure)} of the videos set aside for exams.`] : []),
    ...(r.excluded ? [`${num(r.excluded)} ${r.excluded === 1 ? 'video was' : 'videos were'} left out, because the vision model couldn’t look at ${r.excluded === 1 ? 'it' : 'them'}.`] : []),
    ...(r.verdict === 'unknown' && n ? ['That is too few to say. Another exam shows it new pictures.'] : []),
  ]
}
