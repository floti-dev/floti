import { useEffect, useRef, useState, type JSX } from 'react'

export interface RenameFieldProps {
  /** What is renamed, in a word, for its label: "session". */
  what: string
  /** Its label, where nothing is renamed. */
  label?: string | undefined
  initial: string
  /** The most characters it takes. */
  max?: number | undefined
  /** Null for a name that was cleared, and undefined where nothing is to be written. */
  onDone: (name: string | null | undefined) => void
}

/**
 * The field a panel's name turns into, open for as long as it has the caret.
 *
 * It takes the keyboard, so the terminal under it gets nothing that is typed,
 * and its keys stop here. Enter and a press elsewhere take the name, Escape
 * does not. A field left as it opened writes nothing: the name may be the
 * agent's own title, and writing that would stop it from following the title.
 */
export function RenameField({ what, label = `Rename this ${what}`, initial, max, onDone }: RenameFieldProps): JSX.Element {
  const [value, setValue] = useState(initial)
  const field = useRef<HTMLInputElement>(null)
  // An effect and not `autoFocus`: the menu this was chosen in gives the keyboard back as it goes, which is before.
  useEffect(() => field.current?.focus(), [])
  // Leaving the field by a key takes it away, which is a blur of its own.
  const isDone = useRef(false)
  const done = (name: string | null | undefined): void => {
    if (isDone.current) return
    isDone.current = true
    onDone(name)
  }
  const take = (): void => {
    const name = value.trim()
    done(name === initial ? undefined : name === '' ? null : name)
  }
  return (
    <input
      ref={field}
      data-rename
      aria-label={label}
      placeholder={label}
      maxLength={max}
      value={value}
      onFocus={(event) => event.currentTarget.select()}
      onChange={(event) => setValue(event.target.value)}
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.key !== 'Escape' && event.key !== 'Enter') return
        event.preventDefault()
        if (event.key === 'Enter') take()
        else done(undefined)
      }}
      onBlur={take}
      className="field h-6 w-full min-w-0 rounded-small px-1.5 text-label text-fg outline-none"
    />
  )
}
