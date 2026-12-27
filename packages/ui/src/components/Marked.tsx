import type { JSX } from 'react'

/** A run of text with the characters the query matched in the accent's text tone, and the rest a step back. */
export function Marked({ text, offset, hits }: { text: string; offset: number; hits: ReadonlySet<number> }): JSX.Element {
  const parts: JSX.Element[] = []
  let run = ''
  let lit = false
  const flush = (key: number): void => {
    if (run === '') return
    parts.push(
      lit ? (
        <span key={key} className="text-accent-text">
          {run}
        </span>
      ) : (
        <span key={key} className={hits.size > 0 ? 'text-fg-muted' : undefined}>
          {run}
        </span>
      )
    )
    run = ''
  }
  for (let i = 0; i < text.length; i += 1) {
    const on = hits.has(offset + i)
    if (on !== lit) {
      flush(i)
      lit = on
    }
    run += text[i]
  }
  flush(text.length)
  return <>{parts}</>
}
