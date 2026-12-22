/** The ready-made themes. Their colours live in themes.css; the first is today's look and the fallback. */
export const THEMES = [
  { id: 'alcova', name: 'Alcova', hint: 'Petrol and lilac', own: true, cards: 'below' },
  { id: 'midnight', name: 'Midnight', hint: 'Pure black for OLED', own: true, cards: 'over' },
  { id: 'ember', name: 'Ember', hint: 'Black and orange', own: true, cards: 'below' },
  { id: 'forest', name: 'Forest', hint: 'Deep green and moss', own: true, cards: 'below' },
  { id: 'neon', name: 'Night drive', hint: '80s neon', own: true, cards: 'glass' },
  { id: 'contrast', name: 'High contrast', hint: 'Easiest to read', own: true, cards: 'below' },
  { id: 'onyx', name: 'Onyx', hint: 'One Dark Pro', own: false, cards: 'list' },
  { id: 'amber', name: 'Amber', hint: 'Ayu', own: false, cards: 'below' },
  { id: 'monolith', name: 'Monolith', hint: 'Monokai', own: false, cards: 'list' },
  { id: 'outrun', name: 'Outrun', hint: "Synthwave '84", own: false, cards: 'glass' },
  { id: 'ultraviolet', name: 'Ultraviolet', hint: 'Shades of Purple', own: false, cards: 'glass' },
  { id: 'hearth', name: 'Hearth', hint: 'Gruvbox', own: false, cards: 'below' }
] as const

export type Theme = (typeof THEMES)[number]['id']

/** How scene cards are laid out: a choice of its own, apart from colours. "theme" follows the theme's suggestion. */
export const CARDS = [
  { id: 'theme', name: "Theme's choice" }, { id: 'below', name: 'Text below' }, { id: 'over', name: 'On the picture' },
  { id: 'glass', name: 'Glass label' }, { id: 'big', name: 'Big first' }, { id: 'list', name: 'List' },
] as const
export type Cards = (typeof CARDS)[number]['id']
/** The layout in use: the one chosen, or the one the theme suggests. Your own theme may name one (own); else its base's. */
export function cards(stored: string | null | undefined, theme: Theme, own?: Exclude<Cards, 'theme'>): Exclude<Cards, 'theme'> {
  const c = CARDS.find(x => x.id === stored)?.id ?? 'theme'
  return c === 'theme' ? own ?? THEMES.find(x => x.id === theme)!.cards : c
}
/** A ready-made theme, or your own from a file (see custom.ts). */
export type Choice = Theme | 'custom'

/** A stored value from an older or newer version may name a theme this one lacks: then it is today's look.
 *  So is "custom" once its file is gone or no longer passes. */
export function theme(stored: string | null | undefined, custom = false): Choice {
  if (stored === 'custom' && custom) return 'custom'
  return THEMES.find(t => t.id === stored)?.id ?? 'alcova'
}
