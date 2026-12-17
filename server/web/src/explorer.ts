// The API explorer. Everything comes from this server: the page may not load from or send to any other site.
import { createApiReference } from '@scalar/api-reference'
import '@scalar/api-reference/style.css'
import './explorer.css'

createApiReference('#api', {
  url: '/api/v1/openapi.json',
  // The requests below go out with your own sign-in, as they come from Alcova's own page.
  servers: [{ url: location.origin, description: 'This server' }],
  theme: 'none',
  darkMode: (localStorage.mode ?? 'dark') !== 'light',
  hideDarkModeToggle: true,
  withDefaultFonts: false,
  telemetry: false,
  agent: { disabled: true },
  mcp: { disabled: true },
  showDeveloperTools: 'never',
  hideClientButton: true,
  documentDownloadType: 'json',
  // Otherwise the groups are shut, and their requests can't be found with the browser's own search.
  defaultOpenAllTags: true,
  defaultHttpClient: { targetKey: 'shell', clientKey: 'curl' },
} as Parameters<typeof createApiReference>[1])
