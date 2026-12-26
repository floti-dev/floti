import type { JSX } from 'react'
import { PlugIcon } from './icons'

/**
 * A plugin's icon, drawn as a mask over `currentColor` so it takes the colour
 * of wherever it sits - the rail's idle, hover and current states, a tab's
 * label, a Settings row - like Floti's own icons. Its own colours are ignored
 * on purpose. A block, as Floti's SVGs are, so it centres in its slot rather
 * than sitting on a text baseline. `url` is the `data:` URL main made of the
 * manifest's icon; a plugin without one gets
 * the plug.
 */
export function PluginIcon({ url, size }: { url: string | null; size: number }): JSX.Element {
  if (url === null) return <PlugIcon aria-hidden width={size} height={size} className="block shrink-0" />
  const mask = `url("${url}") center / contain no-repeat`
  return (
    <span
      aria-hidden
      className="block shrink-0 bg-current"
      style={{ width: size, height: size, mask, WebkitMask: mask }}
    />
  )
}
