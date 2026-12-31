/** What the app for Android offers the pages it shows. Undefined in a browser. */
export const phoneApp = (globalThis as { AlcovaApp?: { /** Opens the app's own page, with its lock and server */ own(): void } }).AlcovaApp
