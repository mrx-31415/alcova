/** The ready-made themes. Their colours live in themes.css; the first is Alcova's own look, and the fallback. */
export const THEMES = [
  { id: 'aurora', name: 'Aurora', hint: 'Night blue under green northern lights', cards: 'over', backdrop: 'aurora', morning: 'sunrise' },
  // The look until 0.4. Its id stays, as theme files are based on it, and people may have picked it.
  { id: 'alcova', name: 'Petrol and lilac', hint: 'Deep petrol with soft lilac', cards: 'over', backdrop: 'arcade' },
  { id: 'midnight', name: 'Midnight', hint: 'True black, made for OLED screens', cards: 'over', backdrop: 'moons' },
  { id: 'nightfall', name: 'Nightfall', hint: 'Dusky blue-grey, after Tokyo Night', cards: 'over', backdrop: 'stars', morning: 'clouds' },
  { id: 'onyx', name: 'Onyx', hint: 'Cool slate grey, after One Dark', cards: 'list', backdrop: 'marble' },
  { id: 'lapis', name: 'Lapis', hint: 'Royal blue with touches of gold', cards: 'over', backdrop: 'facets' },
  { id: 'lagoon', name: 'Lagoon', hint: 'Dark water and bright turquoise', cards: 'glass', backdrop: 'swell' },
  { id: 'sprout', name: 'Sprout', hint: 'Slate with fresh green', cards: 'below', backdrop: 'leaves' },
  { id: 'forest', name: 'Forest', hint: 'Deep woodland green and moss', cards: 'below', backdrop: 'stems' },
  { id: 'copper', name: 'Copper', hint: 'Warm brown, copper and patina', cards: 'below', backdrop: 'cogs' },
  { id: 'ember', name: 'Ember', hint: 'Near black with glowing orange', cards: 'below', backdrop: 'embers' },
  { id: 'hearth', name: 'Hearth', hint: 'Earthy and warm, after Gruvbox', cards: 'below', backdrop: 'halftone' },
  { id: 'amber', name: 'Amber', hint: 'Slate blue with golden light, after Ayu', cards: 'below', backdrop: 'dunes' },
  { id: 'garnet', name: 'Garnet', hint: 'Dark wine and ruby red', cards: 'over', backdrop: 'prism' },
  { id: 'blossom', name: 'Blossom', hint: 'Dusky plum and cherry pink', cards: 'glass', backdrop: 'bokeh' },
  { id: 'sorbet', name: 'Sorbet', hint: 'Peach, mint and lilac pastels', cards: 'glass', backdrop: 'gradient' },
  { id: 'neon', name: 'Night drive', hint: 'City lights in pink and cyan', cards: 'glass', backdrop: 'city' },
  { id: 'outrun', name: 'Outrun', hint: 'A purple sunset from the 80s', cards: 'glass', backdrop: 'retro' },
  { id: 'ultraviolet', name: 'Ultraviolet', hint: 'Rich purple and bright yellow', cards: 'glass', backdrop: 'planets' },
  { id: 'monolith', name: 'Monolith', hint: 'Olive grey and hot pink, after Monokai', cards: 'list', backdrop: 'slabs' },
  { id: 'inkwash', name: 'Ink wash', hint: 'Black, white and a hint of paper', cards: 'list', backdrop: 'soft', morning: 'ridgelines' },
  { id: 'contrast', name: 'High contrast', hint: 'The strongest colours, easiest to read', cards: 'below' },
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
  { id: 'aurora', name: 'Aurora' }, { id: 'sunrise', name: 'Sunrise' }, { id: 'stems', name: 'Old forest' }, { id: 'leaves', name: 'Leaves' }, { id: 'clouds', name: 'Clouds' }, { id: 'dunes', name: 'Dunes' }, { id: 'embers', name: 'Embers' }, { id: 'arcade', name: 'Arcade' }, { id: 'city', name: 'City' }, { id: 'retro', name: 'Retro sunset' },
  { id: 'planets', name: 'Planets' }, { id: 'moons', name: 'Moon phases' }, { id: 'slabs', name: 'Monoliths' }, { id: 'marble', name: 'Marble' }, { id: 'cogs', name: 'Clockwork' }, { id: 'threads', name: 'Threads' }, { id: 'window', name: 'Window' }, { id: 'arches', name: 'Arches' }, { id: 'ridgelines', name: 'Ridgelines' }, { id: 'swell', name: 'Swell' }, { id: 'prism', name: 'Prism' }, { id: 'spiral', name: 'Spiral' }, { id: 'contours', name: 'Contours' },
  { id: 'soft', name: 'Soft light' }, { id: 'gradient', name: 'Gradient' }, { id: 'facets', name: 'Facets' },
  { id: 'layers', name: 'Layers' }, { id: 'rings', name: 'Rings' }, { id: 'beams', name: 'Beams' }, { id: 'silk', name: 'Silk' }, { id: 'bokeh', name: 'Bokeh' },
  { id: 'halftone', name: 'Halftone' }, { id: 'stars', name: 'Constellation' }, { id: 'grain', name: 'Film grain' },
] as const
export type Backdrop = (typeof BACKDROPS)[number]['id']
export type Texture = Exclude<Backdrop, 'theme'>
export function backdrop(stored: string | null | undefined, theme: Theme, own?: Texture, light = false): Backdrop {
  const b = BACKDROPS.find(x => x.id === stored)?.id ?? 'theme', t: { id: Theme; backdrop?: Texture; /** In its light version, where a night sky looks odd. */ morning?: Texture } = THEMES.find(x => x.id === theme)!
  return b === 'theme' ? own ?? (light ? t.morning : undefined) ?? t.backdrop ?? 'theme' : b
}
/** A ready-made theme, or your own from a file (see custom.ts). */
export type Choice = Theme | 'custom'

/** A stored value from an older or newer version may name a theme this one lacks: then it is Alcova's own look.
 *  So is "custom" once its file is gone or no longer passes. */
export function theme(stored: string | null | undefined, custom = false): Choice {
  if (stored === 'custom' && custom) return 'custom'
  return THEMES.find(t => t.id === stored)?.id ?? 'aurora'
}
