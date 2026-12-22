/** The ready-made themes. Their colours live in themes.css; the first is today's look and the fallback. */
export const THEMES = [
  { id: 'alcova', name: 'Alcova', hint: 'Petrol and lilac', cards: 'over' },
  { id: 'midnight', name: 'Midnight', hint: 'Pure black for OLED', cards: 'over' },
  { id: 'nightfall', name: 'Nightfall', hint: 'Tokyo Night', cards: 'over' },
  { id: 'onyx', name: 'Onyx', hint: 'One Dark Pro', cards: 'list' },
  { id: 'lapis', name: 'Lapis', hint: 'Deep blue and gold', cards: 'over' },
  { id: 'lagoon', name: 'Lagoon', hint: 'Doki, turquoise', cards: 'glass' },
  { id: 'sprout', name: 'Sprout', hint: 'Vue', cards: 'below' },
  { id: 'forest', name: 'Forest', hint: 'Deep green and moss', cards: 'below' },
  { id: 'copper', name: 'Copper', hint: 'Copper and patina', cards: 'below' },
  { id: 'ember', name: 'Ember', hint: 'Black and orange', cards: 'below' },
  { id: 'hearth', name: 'Hearth', hint: 'Gruvbox', cards: 'below' },
  { id: 'amber', name: 'Amber', hint: 'Ayu', cards: 'below' },
  { id: 'garnet', name: 'Garnet', hint: 'Ruby', cards: 'over' },
  { id: 'blossom', name: 'Blossom', hint: 'Doki, cherry pink', cards: 'glass' },
  { id: 'sorbet', name: 'Sorbet', hint: 'Peach, mint and lilac', cards: 'glass' },
  { id: 'neon', name: 'Night drive', hint: '80s neon', cards: 'glass' },
  { id: 'outrun', name: 'Outrun', hint: "Synthwave '84", cards: 'glass' },
  { id: 'ultraviolet', name: 'Ultraviolet', hint: 'Shades of Purple', cards: 'glass' },
  { id: 'monolith', name: 'Monolith', hint: 'Monokai', cards: 'list' },
  { id: 'inkwash', name: 'Ink wash', hint: 'Black, white and paper', cards: 'list' },
  { id: 'contrast', name: 'High contrast', hint: 'Easiest to read', cards: 'below' },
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
