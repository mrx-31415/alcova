/** Conditions on any field the server knows, as people would put them. */
import type { Schemas } from './api'
import type { Cond } from './filter'

export type Field = { field: string; label: string; kind: string; ops: string[]; sortable: boolean }
type Look = { name: string; group: string; also?: string; unit?: string; scale?: number; step?: number; /** How far off still counts as exactly this, as people round it */ near?: number }
/** How a condition is put: what is sent, and how many values it needs. */
export type Way = { op: string; label: string; not?: boolean; value?: unknown; needs: 0 | 1 | 2 }

export const GROUPS = ['The moment', 'The scene', 'The file', 'Watched and rated', 'People', 'Links', 'Custom fields', 'Other']
const LOOK: Record<string, Look> = {
  title: { name: 'Title', group: 'The scene', also: 'name' },
  date: { name: 'Release date', group: 'The scene', also: 'year released when' },
  production_date: { name: 'Production date', group: 'The scene', also: 'filmed shot made when year' },
  code: { name: 'Code', group: 'The scene', also: 'number id' },
  director: { name: 'Director', group: 'The scene', also: 'made by who' },
  tag_count: { name: 'Number of tags', group: 'The scene', also: 'count few' },
  performer_count: { name: 'Number of performers', group: 'People', also: 'count nobody people' },
  details: { name: 'Details', group: 'The scene', also: 'description text about' },
  cover_size: { name: 'Cover size', group: 'The scene', also: 'picture image thumbnail small longest side pixels', unit: 'px' },
  cover: { name: 'Cover', group: 'The scene', also: 'picture image thumbnail' },
  moments: { name: 'Number of moments', group: 'The scene', also: 'markers count' },
  organized: { name: 'Organized', group: 'The scene', also: 'done finished' },
  created_at: { name: 'Added', group: 'The scene', also: 'new imported when' },
  updated_at: { name: 'Changed', group: 'The scene', also: 'edited modified when' },
  duration: { name: 'Length', group: 'The file', also: 'duration time minutes long short', unit: 'min', scale: 60 },
  height: { name: 'Resolution', group: 'The file', also: 'quality lines height 4k 1080p 720p', unit: 'p' },
  video_codec: { name: 'Video codec', group: 'The file', also: 'format encoding hevc h264 h265 av1 vp9' },
  audio_codec: { name: 'Audio codec', group: 'The file', also: 'sound silent mute format aac opus' },
  container: { name: 'Container', group: 'The file', also: 'format type extension mp4 mkv webm' },
  width: { name: 'Width', group: 'The file', also: 'pixels size picture', unit: 'px' },
  frame_rate: { name: 'Frame rate', group: 'The file', also: 'fps frames a second smooth', unit: 'fps', step: 0.001, near: 0.005 },
  bit_rate: { name: 'Bitrate', group: 'The file', also: 'bits quality', unit: 'Mbit/s', scale: 1e6, step: 0.1, near: 0.05 },
  size: { name: 'File size', group: 'The file', also: 'bytes big large small', unit: 'GB', scale: 1024 ** 3, step: 0.1 },
  captions: { name: 'Captions', group: 'The file', also: 'subtitles subtitle srt vtt text' },
  indexed: { name: 'Indexed for visual search', group: 'The file', also: 'frames vectors embeddings alike similar index' },
  path: { name: 'Path', group: 'The file', also: 'folder file name location where' },
  file: { name: 'The file itself', group: 'The file', also: 'missing gone deleted' },
  duplicate: { name: 'There more than once', group: 'The file', also: 'duplicate copy copies twice double same exact' },
  fingerprint: { name: 'Fingerprint of the file', group: 'The file', also: 'hash oshash md5 checksum missing' },
  looks: { name: 'Fingerprint of its pictures', group: 'The file', also: 'hash phash perceptual alike missing' },
  'my.rating': { name: 'My rating', group: 'Watched and rated', also: 'stars score', unit: 'of 10', scale: 10 },
  'my.favorite': { name: 'Favourite', group: 'Watched and rated', also: 'liked heart' },
  'my.plays': { name: 'Times watched', group: 'Watched and rated', also: 'plays views played count not yet never unwatched' },
  'my.last_played': { name: 'Last watched', group: 'Watched and rated', also: 'played recently when' },
  'my.sparks': { name: 'Sparks', group: 'Watched and rated', also: 'liked appreciation counter count' },
  'my.resume': { name: 'Where I stopped', group: 'Watched and rated', also: 'resume position', unit: 'min', scale: 60 },
  'my.unfinished': { name: 'Stopped part-way', group: 'Watched and rated', also: 'unfinished continue resume' },
  'my.watched': { name: 'Time watched', group: 'Watched and rated', also: 'total duration minutes long played', unit: 'min', scale: 60, near: 0.5 },
  'my.watched_part': { name: 'How much I watched', group: 'Watched and rated', also: 'percent part twice whole times length total', unit: '%', near: 0.5 },
  age_at_scene: { name: 'Age of someone in it', group: 'People', also: 'performer old young years' },
  lookup: { name: 'On any database', group: 'Links', also: 'site stashdb lookup looked up found missing unlinked match suggestion waiting review' },
  'my.favorite_performer': { name: 'A favourite performer in it', group: 'People', also: 'favourites favorite liked heart star' },
  'moment.created_at': { name: 'Moment added', group: 'The moment', also: 'new made created when' },
  orientation: { name: 'Orientation', group: 'The file', also: 'portrait landscape square vertical horizontal upright shape' },
  file_count: { name: 'Number of files', group: 'The file', also: 'count more than one several versions copies' },
  links: { name: 'Web link', group: 'Links', also: 'url address site website' },
  service_count: { name: 'Number of services', group: 'Links', also: 'count linked database stashdb stash id' },
  services: { name: 'Linked to a service', group: 'Links', also: 'stashdb stash id metadata known' },
}

const OWN = 'custom:'
export const look = (f: Field): Look => LOOK[f.field] ?? (f.kind === 'lookup' ? { name: `On ${f.label}`, group: 'Links', also: 'database site lookup found missing unlinked match suggestion waiting' } : null) ?? { name: f.label, group: f.field.startsWith(OWN) ? 'Custom fields' : 'Other' }
/** A custom field as one to ask about: with numbers only, for more and less. */
export const own = (name: string, numbers: boolean, label = name): Field => ({ field: OWN + name, label, kind: numbers ? 'number' : 'text', sortable: false, ops: numbers ? ['eq', 'gte', 'lte', 'between', 'is_null'] : ['contains', 'eq', 'is_null'] })
/** The field of a condition that nothing has any more, by what was asked of it. */
export const lost = (c: Cond): Field | undefined => (c.field.startsWith(OWN) ? own(c.field.slice(OWN.length), typeof (Array.isArray(c.value) ? c.value[0] : c.value) === 'number') : undefined)
export type Test = Schemas['CustomTest']
/** As `/performers/query` takes them, and back again with the text for their chips. */
export const tests = (l: Cond[]): Test[] => l.filter(c => !c.off).map(c => ({ field: c.field.slice(OWN.length), op: c.op, ...('value' in c ? { value: c.value as Test['value'] } : {}), ...(!c.invert !== !c.not ? { not: true } : {}) }))
export function untested(t: Test): Cond | null {
  const f = lost({ field: OWN + t.field, op: t.op, value: t.value, text: '' })!, all = ways(f), same = all.find(w => w.op === t.op && !!w.not === !!t.not), way = same ?? all.find(w => w.op === t.op && !w.not)
  if (!way || (way.needs === 2) !== Array.isArray(t.value) || (way.needs === 1 && typeof t.value !== 'number' && typeof t.value !== 'string')) return null
  return { ...make(f, way, way.needs ? [t.value].flat() : []), ...(same ? {} : { not: true }) }
}
// Tags, performers, studios, folders and collections have lists of their own in the panel.
/** A moment's own, which only the page of moments can ask for. */
export const ADDED: Field = { field: 'moment.created_at', label: 'When the moment was added', kind: 'time', ops: ['gte', 'lte', 'between', 'eq'], sortable: false }
export const usable = (f: Field) => !['tags', 'performers', 'studios', 'folders', 'collections', 'scenes'].includes(f.kind)

/** The fields that fit what was typed, by group. Every word has to be found in the name or what it is also called. */
export function find(fields: Field[], typed: string): [string, Field[]][] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean)
  const fits = (f: Field) => { const l = look(f), hay = `${l.name} ${l.also ?? ''} ${f.label} ${f.field}`.toLowerCase(); return words.every(w => hay.includes(w)) }
  const shown = fields.filter(f => usable(f) && fits(f))
  return GROUPS.map(g => [g, shown.filter(f => look(f).group === g)] as [string, Field[]]).filter(([, l]) => l.length)
}

const LOOKED = [['a match is waiting', 'waiting'], ['nothing found', 'nothing'], ['no lookup known', 'unknown'], ['linked', 'linked']]
/** The ways this field can be compared, only those the server can answer. */
export function ways(f: Field): Way[] {
  const has = (op: string) => f.ops.includes(op), out: Way[] = []
  const add = (w: Way) => { if (has(w.op)) out.push(w) }
  const when = f.kind === 'date' || f.kind === 'time'
  switch (f.kind) {
    case 'yesno': add({ op: 'eq', label: 'yes', value: true, needs: 0 }); add({ op: 'eq', label: 'no', value: false, needs: 0 }); break
    // How far looking up a scene got. The first word is about the site, as that is the name of the field.
    case 'lookup': for (const [label, state] of LOOKED) if (state !== 'linked' || f.field !== 'lookup') add({ op: 'any', label, value: [state], needs: 0 }); break
    case 'picture': add({ op: 'is_null', label: 'is there', not: true, needs: 0 }); add({ op: 'is_null', label: 'is missing', needs: 0 }); break
    // Which of them are chosen from a list.
    case 'choice':
      if (f.field === 'services') { add({ op: 'is_null', label: 'yes', not: true, needs: 0 }); add({ op: 'is_null', label: 'no', needs: 0 }); add({ op: 'any', label: 'to', needs: 1 }); add({ op: 'any', label: 'not to', not: true, needs: 1 }); break }
      add({ op: 'any', label: 'is', needs: 1 }); add({ op: 'any', label: 'is not', not: true, needs: 1 }); add({ op: 'is_null', label: 'is not known', needs: 0 }); add({ op: 'is_null', label: 'is known', not: true, needs: 0 }); break
    case 'text':
      add({ op: 'contains', label: 'contains', needs: 1 }); add({ op: 'eq', label: 'is exactly', needs: 1 })
      add({ op: 'is_null', label: 'is empty', needs: 0 }); add({ op: 'is_null', label: 'is not empty', not: true, needs: 0 }); break
    default:
      if (f.field === 'cover_size') {
        add({ op: 'lt', label: 'smaller than 700 px', value: 700, needs: 0 })
        add({ op: 'lte', label: 'at most 480 px', value: 480, needs: 0 })
        add({ op: 'is_unknown', label: 'unknown size', needs: 0 })
        add({ op: 'is_missing', label: 'no cover', needs: 0 })
      }
      add({ op: 'gte', label: when ? 'on or after' : 'at least', needs: 1 }); add({ op: 'lte', label: when ? 'on or before' : 'at most', needs: 1 })
      add({ op: 'between', label: 'between', needs: 2 }); add({ op: 'eq', label: when ? 'on' : 'exactly', needs: 1 })
      // Nothing is known of what was never opened, which isn't the same as watched for no time.
      const none = f.field === 'my.watched' ? ['never opened', 'opened before'] : f.field.startsWith(OWN) ? ['is empty', 'is not empty'] : ['is not known', 'is known']
      add({ op: 'is_null', label: none[0], needs: 0 }); add({ op: 'is_null', label: none[1], not: true, needs: 0 })
  }
  return out
}

const WORDS: Record<string, string> = { h264: 'H.264', hevc: 'HEVC (H.265)', mpeg4: 'MPEG-4', mpeg2video: 'MPEG-2', mpeg1video: 'MPEG-1', vc1: 'VC-1', wmv3: 'WMV 9', wmv2: 'WMV 8', wmv1: 'WMV 7', rv40: 'RealVideo 9', flv1: 'FLV', theora: 'Theora',
  none: 'none (silent)', eac3: 'E-AC-3', ac3: 'AC-3', opus: 'Opus', vorbis: 'Vorbis', wmav2: 'WMA', matroska: 'Matroska (MKV)', webm: 'WebM', landscape: 'Landscape', portrait: 'Portrait', square: 'Square', 'https://stashdb.org/graphql': 'StashDB', 'https://theporndb.net/graphql': 'ThePornDB', 'https://fansdb.cc/graphql': 'FansDB', asf: 'WMV (ASF)', mpegts: 'MPEG-TS' }
/** A value from a short list, as people write it. */
export const word = (v: string) => WORDS[v] ?? (v.includes('://') ? v.split('/')[2] : v.toUpperCase())
export const unit = (f: Field) => look(f).unit ?? ''
export const step = (f: Field) => look(f).step ?? (f.field.startsWith(OWN) ? 'any' : 1)
/** What kind of box a value is typed in. */
export const input = (f: Field) => (f.kind === 'date' || f.kind === 'time' ? 'date' : f.kind === 'text' ? 'text' : 'number')

/** Whether what was typed is enough. Half typed is not the same as finding nothing. */
// A number box gives a number, or null when it is empty.
const strings = (typed: unknown[]) => typed.map(t => (t == null ? '' : String(t)))
export function ready(f: Field, w: Way, typed: unknown[]) {
  if (f.kind === 'choice') return !w.needs || strings(typed).some(Boolean)
  const some = strings(typed).slice(0, w.needs)
  if (some.length < w.needs) return false
  if (input(f) === 'number') return some.every(t => t.trim() !== '' && Number.isFinite(+t))
  if (input(f) === 'date') return some.every(t => /^\d{4}-\d{2}-\d{2}$/.test(t))
  return some.every(t => t.trim() !== '')
}

const DAY = 86400
/** A typed value as the server counts it. The end of a time range takes in the whole day. */
function value(f: Field, t: string, end: boolean): unknown {
  if (f.kind === 'date') return t
  if (f.kind === 'time') return Math.floor(new Date(t + 'T00:00:00').getTime() / 1000) + (end ? DAY - 1 : 0)
  if (input(f) === 'number') return +t * (look(f).scale ?? 1)
  return t.trim()
}

/** The condition, with the text its chip shows. */
export function make(f: Field, w: Way, given: unknown[]): Cond {
  const typed = strings(given)
  const name = look(f).name, u = unit(f) ? ' ' + unit(f) : ''
  const shown = (t: string) => (input(f) === 'text' ? `“${t.trim()}”` : t + u)
  let v: unknown, text: string
  if (f.kind === 'choice' && w.needs) { const some = typed.filter(Boolean); v = some; text = `${f.field === 'services' ? (w.not ? 'Not linked to' : 'Linked to') : `${name} ${w.label}`} ${some.map(word).join(' or ')}` }
  else if (w.needs === 0) { v = w.value; text = f.kind === 'yesno' || f.field === 'services' || f.kind === 'lookup' || f.field === 'my.watched' || f.field === 'cover_size' ? `${name}: ${w.label}` : `${name} ${w.label}` }
  else if (w.needs === 2) { v = [value(f, typed[0], false), value(f, typed[1], true)]; text = `${name} ${typed[0]} to ${shown(typed[1])}` }
  else {
    // "On" a day of a time is the whole of that day.
    if (f.kind === 'time' && w.op === 'eq') return { field: f.field, op: 'between', value: [value(f, typed[0], false), value(f, typed[0], true)], text: `${name} on ${typed[0]}` }
    // 23.976 is written for 24000/1001, and nobody types a bitrate to the bit. Nothing at all is exact.
    const { near, scale = 1 } = look(f)
    if (near && w.op === 'eq' && +typed[0]) return { field: f.field, op: 'between', value: [(+typed[0] - near) * scale, (+typed[0] + near) * scale], text: `${name} ${w.label} ${shown(typed[0])}` }
    v = value(f, typed[0], w.op === 'lte'); text = `${name} ${w.label} ${shown(typed[0])}`
  }
  return { field: f.field, op: w.op, ...(v === undefined ? {} : { value: v }), text, ...(w.not ? { invert: true } : {}) }
}

/** What was chosen and typed for a condition, to change it: the opposite of make. Nothing if it wasn't made here. */
export function taken(f: Field, c: Cond): { way: number; values: string[] } | null {
  const given = (Array.isArray(c.value) ? c.value : [c.value]) as (string | number)[], { scale = 1 } = look(f)
  const day = (at: number) => { const d = new Date(at * 1000), two = (n: number) => String(n).padStart(2, '0'); return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}` }
  // Without what counting in another unit leaves far behind the point.
  const back = (v: string | number) => (f.kind === 'time' ? day(+v) : input(f) === 'number' ? String(+(+v / scale).toPrecision(10)) : String(v))
  const all = ways(f)
  for (const [way, w] of all.entries()) {
    // Exactly a number can be sent as just around it, so the middle is tried too.
    const tries = !w.needs ? [[]] : f.kind === 'choice' ? [given.map(String)] : w.needs === 2 ? [given.map(back)] : [[back(given[0])], ...(input(f) === 'number' && given.length === 2 ? [[back((+given[0] + +given[1]) / 2)]] : [])]
    for (const values of tries) { if (values.length < w.needs) continue; const m = make(f, w, values); if (m.text === c.text && m.op === c.op && !m.invert === !c.invert) return { way, values } }
  }
  return null
}

/** The parts of the filter panel these fields are in, and those that are asked for most, which come first. */
const PART: Record<string, string> = { 'The scene': 'Scene', Links: 'Scene', 'The file': 'Video' }
const FIRST = ['date', 'title', 'created_at', 'tag_count', 'cover_size', 'duration', 'height', 'orientation', 'video_codec', 'size', 'my.plays', 'my.favorite', 'my.rating', 'my.last_played', 'my.unfinished', 'my.favorite_performer', 'performer_count', 'age_at_scene']
export const partOf = (f: Field) => PART[look(f).group] ?? look(f).group
/** Whether what was typed is the name of a part of the panel, or begins one of its words. A letter or two could be anything. */
export const called = (name: string, typed: string) => { const t = typed.trim().toLowerCase(); return t.length > 2 && (' ' + name.toLowerCase()).includes(' ' + t) }
/** What to show for what was typed: the fields that fit it, then the rest of a part by that name. */
export function search(fields: Field[], typed: string): Field[] {
  const fit = find(fields, typed).flatMap(([, l]) => l)
  // In the panel, fields about people are in the part Performers.
  const more = fields.filter(f => usable(f) && !fit.includes(f) && called(partOf(f) === 'People' ? 'Performers' : partOf(f), typed))
  return [...fit, ...more]
}
/** The fields of a part, and how many of them come before More. A last one or two aren't worth hiding. */
export function inPart(fields: Field[], name: string): { rows: Field[]; few: number } {
  const all = fields.filter(f => usable(f) && partOf(f) === name), first = FIRST.flatMap(n => all.filter(f => f.field === n)), rows = [...first, ...all.filter(f => !first.includes(f))]
  return { rows, few: first.length && rows.length - first.length > 2 ? first.length : rows.length }
}
