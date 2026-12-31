type Offers = {
  /** Opens the app's own page, with its lock, server and version */
  own(): void
  /** The version of the app that is out, if it is newer than this one */
  newer?(): string | null
}
/** What the app for Android offers the pages it shows. Undefined in a browser. */
export const phoneApp = (globalThis as { AlcovaApp?: Offers }).AlcovaApp
