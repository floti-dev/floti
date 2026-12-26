import type { ComponentPropsWithRef, JSX, ReactNode } from 'react'
import { useId } from 'react'
import { cn } from '../lib/cn'
import { CloseIcon, SearchIcon } from './icons'

/** A one-line field's look, for an input `TextInput` cannot be. */
export const FIELD = 'field h-[34px] w-full min-w-0 px-2.5 text-[13px] select-text focus:outline-none'
/** The label over a field. */
export const FIELD_LABEL = 'block text-label text-fg-muted'

export interface TextInputProps extends Omit<ComponentPropsWithRef<'input'>, 'size'> {
  /** `xs` is 24px, for a name changed in its place. */
  size?: 'md' | 'xs' | undefined
  /** A path, a command, an address: anything a machine reads. */
  mono?: boolean | undefined
}

/** One line to write in (DESIGN.md 4). `aria-invalid` draws it refused. */
export function TextInput({ mono = false, size = 'md', type = 'text', className, ...rest }: TextInputProps): JSX.Element {
  return <input type={type} className={cn(FIELD, mono && 'font-mono text-code', size === 'xs' && 'h-6 rounded-small px-1.5', className)} {...rest} />
}

export interface FieldProps {
  label: string
  /** One sentence under it, while there is no error. */
  hint?: ReactNode | undefined
  /** What is wrong with what was written, in its place. */
  error?: string | null | undefined
  /** Beside the label, at its right. */
  aside?: ReactNode | undefined
  /** The control, given what ties it to its label and its error. */
  children: (control: { id: string; 'aria-invalid': true | undefined; 'aria-describedby': string | undefined }) => ReactNode
}

/** A control under its label, with its hint or what is wrong with it below. */
export function Field({ label, hint, error, aside, children }: FieldProps): JSX.Element {
  const id = useId()
  const wrong = error !== undefined && error !== null && error !== ''
  const said = wrong || hint !== undefined
  return (
    <div className="min-w-0">
      <div className="mb-1.5 flex items-center gap-2">
        <label htmlFor={id} className={cn(FIELD_LABEL, 'min-w-0 flex-1')}>
          {label}
        </label>
        {aside}
      </div>
      {children({ id, 'aria-invalid': wrong ? true : undefined, 'aria-describedby': said ? `${id}-said` : undefined })}
      {said && (
        <p id={`${id}-said`} role={wrong ? 'alert' : undefined} className={cn('mt-1.5 text-meta', wrong ? 'text-danger' : 'text-fg-subtle')}>
          {wrong ? error : hint}
        </p>
      )}
    </div>
  )
}

export interface SearchProps extends Omit<ComponentPropsWithRef<'input'>, 'value' | 'onChange' | 'type' | 'size' | 'aria-label'> {
  /** `sm` is 28px, for a bar. */
  size?: 'md' | 'sm' | undefined
  /** What it searches: its name, and its placeholder unless one is given. */
  label: string
  value: string
  onChange: (value: string) => void
  /** Draws the cross that empties it, under this name. */
  clearLabel?: string | undefined
  /** After the words: a count, a shortcut. */
  trailing?: ReactNode | undefined
}

/** A field that filters or finds (DESIGN.md 4): a glass, the words, and what follows them. */
export function Search({
  label,
  value,
  onChange,
  clearLabel,
  trailing,
  placeholder = label,
  size = 'md',
  disabled,
  className,
  ...rest
}: SearchProps): JSX.Element {
  return (
    <div className={cn('field flex min-w-0 items-center gap-2 pr-1.5', size === 'md' ? 'h-[34px] pl-2.5' : 'h-7 rounded-raised pl-2', className)}>
      <SearchIcon width={size === 'md' ? 16 : 14} height={size === 'md' ? 16 : 14} className="shrink-0 text-fg-muted" />
      <input
        type="text"
        aria-label={label}
        value={value}
        placeholder={placeholder}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        className="field-bare h-full flex-1 text-[13px] select-text focus:outline-none"
        {...rest}
      />
      {trailing}
      {clearLabel !== undefined && value !== '' && (
        <button
          type="button"
          aria-label={clearLabel}
          title={clearLabel}
          onClick={() => onChange('')}
          className="grid size-5 shrink-0 place-items-center rounded-small text-fg-muted transition-colors hover:bg-fill-faint hover:text-fg"
        >
          <CloseIcon width={12} height={12} />
        </button>
      )}
    </div>
  )
}
