/** A file bundled into one classic script, as text. See `inline-script.ts`. */
declare module '*?script' {
  const source: string
  export default source
}

/** Where a file bundled beside the main process is on disk, as electron-vite's `?asset` gives it. */
declare module '*?asset' {
  const path: string
  export default path
}

/** A file's text, as Vite's `?raw` gives it. */
declare module '*?raw' {
  const text: string
  export default text
}
