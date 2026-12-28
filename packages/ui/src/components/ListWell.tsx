import { useState, type JSX } from 'react'
import { CloseIcon } from './icons'

export interface ListWellProps {
  items: readonly string[]
  onChange: (items: string[]) => void
  /** The name of the input that adds one. */
  label: string
  placeholder: string
  readOnly?: boolean | undefined
  invalid?: boolean | undefined
  'data-agent-field'?: string | undefined
}

/**
 * A short list written in a field: each item with a cross, then a place to
 * type the next, taken on Enter or on leaving it (DESIGN.md 4).
 */
export function ListWell({
  items,
  onChange,
  label,
  placeholder,
  readOnly = false,
  invalid = false,
  'data-agent-field': field
}: ListWellProps): JSX.Element {
  const [typed, setTyped] = useState('')
  const add = (): void => {
    const item = typed.trim()
    if (item === '') return
    if (!items.includes(item)) onChange([...items, item])
    setTyped('')
  }
  return (
    <div data-agent-field={field} className="field flex min-h-[34px] flex-wrap items-center gap-1 px-1.5 py-1">
      {items.map((item) => (
        <span
          key={item}
          data-item={item}
          title={item}
          className="flex max-w-full min-w-0 items-center gap-1 rounded-small bg-fill px-1.5 py-0.5 font-mono text-meta text-fg"
        >
          <span className="min-w-0 truncate">{item}</span>
          {!readOnly && (
            <button
              type="button"
              aria-label={`Remove ${item}`}
              onClick={() => onChange(items.filter((each) => each !== item))}
              className="shrink-0 text-fg-subtle hover:text-fg"
            >
              <CloseIcon width={8} height={8} />
            </button>
          )}
        </span>
      ))}
      {!readOnly && (
        <input
          aria-label={label}
          placeholder={placeholder}
          aria-invalid={invalid || undefined}
          value={typed}
          spellCheck={false}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={add}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault()
              add()
            } else if (e.key === 'Backspace' && typed === '' && items.length > 0) {
              onChange(items.slice(0, -1))
            }
          }}
          className="field-bare min-w-[90px] flex-1 px-1 font-mono text-meta placeholder:font-sans focus:outline-none"
        />
      )}
    </div>
  )
}
