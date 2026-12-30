const MB = 1_000_000

const inMb = (bytes: number): string => String(Math.round(bytes / MB))

/** `672 MB`, as a download is counted. */
export const downloadSize = (bytes: number): string => `${inMb(bytes)} MB`

/** `214 of 672 MB`. */
export const downloadedOf = (here: number, bytes: number): string => `${inMb(Math.min(here, bytes))} of ${downloadSize(bytes)}`
