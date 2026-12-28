import { useEffect, useRef, useState, type JSX } from 'react'
import { useOwnWindow } from '../../lib/ownWindow'

export interface RenameFieldProps {
  /** What is renamed, in a word, for its label: "session". */
  what: string
  /** Its label, where nothing is renamed. */
  label?: string | undefined
  initial: string
  /** The most characters it takes. */
  max?: number | undefined
  /** It opened by itself, as something else was opened that may take the keyboard a moment later: it keeps it. */
  holds?: boolean | undefined
  /** Null for a name that was cleared, and undefined where nothing is to be written. `byKey` is false for a press elsewhere, which has the keyboard then. */
  onDone: (name: string | null | undefined, byKey: boolean) => void
}

/**
 * The field a panel's name turns into, open for as long as it has the caret.
 *
 * It takes the keyboard, so the terminal under it gets nothing that is typed,
 * and its keys stop here. Enter and a press elsewhere take the name, Escape
 * does not. A field left as it opened writes nothing: the name may be the
 * agent's own title, and writing that would stop it from following the title.
 */
export function RenameField({ what, label = `Rename this ${what}`, initial, max, holds = false, onDone }: RenameFieldProps): JSX.Element {
  const [value, setValue] = useState(initial)
  const field = useRef<HTMLInputElement>(null)
  // An effect and not `autoFocus`: the menu this was chosen in gives the keyboard back as it goes, which is before.
  useEffect(() => field.current?.focus(), [])
  const view = useOwnWindow()
  const isHeld = useRef(holds)
  useEffect(() => {
    if (!isHeld.current) return undefined
    // On the next frame a panel that was just drawn has given its terminal the keyboard.
    const frame = view.requestAnimationFrame(() => {
      field.current?.focus()
      isHeld.current = false
    })
    return () => view.cancelAnimationFrame(frame)
  }, [view])
  // Leaving the field by a key takes it away, which is a blur of its own.
  const isDone = useRef(false)
  const done = (name: string | null | undefined, byKey: boolean): void => {
    if (isDone.current) return
    isDone.current = true
    onDone(name, byKey)
  }
  const take = (byKey: boolean): void => {
    const name = value.trim()
    done(name === initial ? undefined : name === '' ? null : name, byKey)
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
        if (event.key === 'Enter') take(true)
        else done(undefined, true)
      }}
      onBlur={() => {
        if (!isHeld.current) take(false)
      }}
      className="field h-6 w-full min-w-0 rounded-small px-1.5 text-label text-fg outline-none"
    />
  )
}
