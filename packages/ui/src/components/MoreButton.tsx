import { useRef, useState, type JSX } from 'react'
import { IconButton } from './IconButton'
import { MoreIcon } from './icons'
import { Menu, type MenuEntry } from './Menu'

/** A row's … button: a menu of what can be done with the thing the row is of. */
export function MoreButton({
  label,
  entries,
  onSelect,
  disabled = false,
  ...rest
}: {
  /** What the menu is of: `More for willow`. */
  label: string
  entries: readonly MenuEntry[]
  onSelect: (id: string) => void
  disabled?: boolean | undefined
} & Record<`data-${string}`, string>): JSX.Element {
  const ref = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState<DOMRect | null>(null)
  return (
    <>
      <IconButton
        {...rest}
        ref={ref}
        size="sm"
        label={label}
        aria-haspopup="menu"
        aria-expanded={open !== null}
        disabled={disabled}
        onClick={() => setOpen((now) => (now === null ? (ref.current?.getBoundingClientRect() ?? null) : null))}
      >
        <MoreIcon width={14} height={14} />
      </IconButton>
      {open !== null && (
        <Menu
          label={label}
          entries={entries}
          at={{ below: open }}
          anchorRef={ref}
          onSelect={(id) => {
            setOpen(null)
            onSelect(id)
          }}
          onDismiss={() => setOpen(null)}
        />
      )}
    </>
  )
}
