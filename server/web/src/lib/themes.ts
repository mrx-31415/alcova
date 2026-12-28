/** The ready-made themes. Their colours live in themes.css; the first is Alcova's own look, and the fallback. */
export const THEMES = [
  { id: 'aurora', name: 'Aurora', hint: "Alcova's own, northern lights", cards: 'over', backdrop: 'aurora' },
  // The look until 0.4. Its id stays, as theme files are based on it, and people may have picked it.
  { id: 'alcova', name: 'Petrol and lilac', hint: "Alcova's first look", cards: 'over', backdrop: 'arches' },
  { id: 'midnight', name: 'Midnight', hint: 'Pure black for OLED', cards: 'over' },
  { id: 'nightfall', name: 'Nightfall', hint: 'Tokyo Night', cards: 'over', backdrop: 'stars' },
  { id: 'onyx', name: 'Onyx', hint: 'One Dark Pro', cards: 'list' },
  { id: 'lapis', name: 'Lapis', hint: 'Deep blue and gold', cards: 'over', backdrop: 'facets' },
  { id: 'lagoon', name: 'Lagoon', hint: 'Doki, turquoise', cards: 'glass', backdrop: 'swell' },
  { id: 'sprout', name: 'Sprout', hint: 'Vue', cards: 'below', backdrop: 'gradient' },
  { id: 'forest', name: 'Forest', hint: 'Deep green and moss', cards: 'below', backdrop: 'ridgelines' },
  { id: 'copper', name: 'Copper', hint: 'Copper and patina', cards: 'below', backdrop: 'contours' },
  { id: 'ember', name: 'Ember', hint: 'Black and orange', cards: 'below' },
  { id: 'hearth', name: 'Hearth', hint: 'Gruvbox', cards: 'below' },
  { id: 'amber', name: 'Amber', hint: 'Ayu', cards: 'below' },
  { id: 'garnet', name: 'Garnet', hint: 'Ruby', cards: 'over', backdrop: 'prism' },
  { id: 'blossom', name: 'Blossom', hint: 'Doki, cherry pink', cards: 'glass', backdrop: 'bokeh' },
  { id: 'sorbet', name: 'Sorbet', hint: 'Peach, mint and lilac', cards: 'glass', backdrop: 'gradient' },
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
/** What is drawn behind the page, also a choice of its own. "theme" is what the theme has: one it names, or its own glow, grid or grain. */
export const BACKDROPS = [
  { id: 'theme', name: "Theme's choice" }, { id: 'plain', name: 'Plain' },
  { id: 'aurora', name: 'Aurora' }, { id: 'window', name: 'Window' }, { id: 'arches', name: 'Arches' }, { id: 'ridgelines', name: 'Ridgelines' }, { id: 'swell', name: 'Swell' }, { id: 'prism', name: 'Prism' }, { id: 'spiral', name: 'Spiral' }, { id: 'contours', name: 'Contours' },
  { id: 'gradient', name: 'Gradient' }, { id: 'facets', name: 'Facets' },
  { id: 'layers', name: 'Layers' }, { id: 'rings', name: 'Rings' }, { id: 'beams', name: 'Beams' }, { id: 'silk', name: 'Silk' }, { id: 'bokeh', name: 'Bokeh' },
  { id: 'halftone', name: 'Halftone' }, { id: 'stars', name: 'Constellation' }, { id: 'grain', name: 'Film grain' },
] as const
export type Backdrop = (typeof BACKDROPS)[number]['id']
export type Texture = Exclude<Backdrop, 'theme'>
export function backdrop(stored: string | null | undefined, theme: Theme, own?: Texture): Backdrop {
  const b = BACKDROPS.find(x => x.id === stored)?.id ?? 'theme', t: { id: Theme; backdrop?: Texture } = THEMES.find(x => x.id === theme)!
  return b === 'theme' ? own ?? t.backdrop ?? 'theme' : b
}
/** A ready-made theme, or your own from a file (see custom.ts). */
export type Choice = Theme | 'custom'

/** A stored value from an older or newer version may name a theme this one lacks: then it is Alcova's own look.
 *  So is "custom" once its file is gone or no longer passes. */
export function theme(stored: string | null | undefined, custom = false): Choice {
  if (stored === 'custom' && custom) return 'custom'
  return THEMES.find(t => t.id === stored)?.id ?? 'aurora'
}
