/** What a link in a note names: a file or a folder, and where in it. */
export interface NoteLink {
  /** As the host's answer names it, percent-encoding undone. Empty for the note itself. */
  readonly target: string
  /** What is after the `#`, or null. */
  readonly place: string | null
  /** Whether it is a `[[link]]`, which names a note and is no path. */
  readonly isWiki: boolean
}

/**
 * What an ordinary link's address names, or null for one that is none of the
 * computer's files: anything with a scheme, and a path on another computer.
 */
export function noteLink(href: string): NoteLink | null {
  const cut = href.indexOf('#')
  const address = decoded(cut < 0 ? href : href.slice(0, cut))
  const place = cut < 0 ? null : decoded(href.slice(cut + 1)) || null
  if (address === '' && place === null) return null
  const target = address.replace(/^\/(?=[a-z]:[\\/])/i, '')
  const isElsewhere = /^[\\/]{2}/.test(target) || (/^[a-z][a-z\d+.-]*:/i.test(target) && !/^[a-z]:[\\/]/i.test(target))
  return isElsewhere || target.includes('\0') ? null : { target, place, isWiki: false }
}

const WIKI = /!?\[\[([^[\]\n]+)\]\]/g

/** `text` in stretches, each `[[link]]` in it one of its own, by the words it shows. */
export function splitWikiLinks(text: string): readonly { readonly text: string; readonly link?: NoteLink }[] {
  const stretches: { text: string; link?: NoteLink }[] = []
  let from = 0
  for (const { 0: whole, 1: inner = '', index } of text.matchAll(WIKI)) {
    if (index > from) stretches.push({ text: text.slice(from, index) })
    from = index + whole.length
    const [named = '', ...alias] = inner.split('|')
    const [name = '', ...after] = named.split('#')
    const target = name.trim()
    const place = after.join('#').trim() || null
    const label = alias.join('|').trim() || (target === '' ? (place ?? inner) : place === null ? target : `${target} § ${place}`)
    stretches.push({ text: label, link: { target, place, isWiki: true } })
  }
  if (from < text.length || stretches.length === 0) stretches.push({ text: text.slice(from) })
  return stretches
}

/** The line `L12` or `L12-L20` names, or null. */
export function lineOf(place: string): number | null {
  const line = Number(/^L(\d{1,7})(?:-L?\d+)?$/i.exec(place)?.[1] ?? 0)
  return line > 0 ? line : null
}

/** A heading's anchor, as the host makes it. */
export const headingSlug = (text: string): string =>
  text
    .toLowerCase()
    .replace(/[^\p{Alphabetic}\p{N}\s-]/gu, '')
    .split(/\s+/)
    .filter((word) => word !== '')
    .join('-')

function decoded(text: string): string {
  try {
    return decodeURIComponent(text)
  } catch {
    return text
  }
}
