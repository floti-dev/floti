const MB = 1_000_000
const GB = 1_000 * MB

/** In the unit that `of` is counted in: whole MB, or GB with one place. */
const counted = (bytes: number, of: number): string => (of < GB ? String(Math.round(bytes / MB)) : (bytes / GB).toFixed(1))
const unit = (bytes: number): string => (bytes < GB ? 'MB' : 'GB')

/** `672 MB` or `2.8 GB`, as a download is counted. */
export const downloadSize = (bytes: number): string => `${counted(bytes, bytes)} ${unit(bytes)}`

/** `214 of 672 MB`. */
export const downloadedOf = (here: number, bytes: number): string => `${counted(Math.min(here, bytes), bytes)} of ${downloadSize(bytes)}`
