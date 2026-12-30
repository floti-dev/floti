import type { JSX, ReactNode } from 'react'
import { useContext, useEffect, useId, useRef, useState, type RefObject } from 'react'
import { cn } from '../lib/cn'
import { Button } from './Button'
import { FIELD } from './Field'
import { iconButtonClass } from './IconButton'
import { HostSwitch } from './HostSwitch'
import { BackIcon, CheckIcon, WarnIcon } from './icons'
import { SettingResultContext, SettingsPlaceContext } from './settings/place'
import { matchedParts } from './settings/matching'
import { settingsSection, type SettingsSectionId } from './SettingsSections'

/**
 * The parts every Settings page is drawn with: the page itself, its groups,
 * its rows and their controls.
 *
 * Out of `SettingsPane` so a page drawn somewhere else - a plugin's, the
 * plugins list, the secrets - is the same page rather than a likeness of it.
 */

/**
 * A Settings page: its title, the computer its values are of or its one
 * action at the right, and its groups. An inner page has the way back to its
 * parent over its title.
 */
export function SettingsPage({
  section,
  title,
  hint,
  aside,
  children,
  ...rest
}: {
  section: SettingsSectionId
  /** Its name in the list, unless it is one thing's own page. */
  title?: string | undefined
  hint?: ReactNode | undefined
  /** At the title's right: the page's own actions. */
  aside?: ReactNode | undefined
  children: ReactNode
} & Record<`data-${string}`, unknown>): JSX.Element {
  const { choice, onOpen } = useContext(SettingsPlaceContext)
  const { label, hosted, under } = settingsSection(section)
  const parent = under === undefined ? null : settingsSection(under)
  return (
    <SettingsSheet
      data-settings-section={section}
      {...rest}
      title={title ?? label}
      hint={hint}
      close={hosted}
      above={
        parent !== null &&
        onOpen !== undefined && (
          <Button
            kind="quiet"
            size="sm"
            data-settings-back={parent.id}
            icon={<BackIcon width={14} height={14} />}
            className="mb-1 -ml-2"
            onClick={() => onOpen(parent.id)}
          >
            {parent.label}
          </Button>
        )
      }
      aside={
        <>
          {hosted === true && choice !== undefined && <HostSwitch surface="Settings" form="flat" {...choice} />}
          {aside !== undefined && <div className="flex shrink-0 items-center gap-2">{aside}</div>}
        </>
      }
    >
      {children}
    </SettingsSheet>
  )
}

/** What a page and the search's results are laid out on: a title, what is at its right, and the rows. */
export function SettingsSheet({
  title,
  hint,
  above,
  aside,
  close = false,
  children,
  ...rest
}: {
  title: string
  hint?: ReactNode | undefined
  above?: ReactNode | undefined
  aside?: ReactNode | undefined
  /** Its rows start nearer its title: a page of many. */
  close?: boolean | undefined
  children: ReactNode
} & Record<`data-${string}`, unknown>): JSX.Element {
  return (
    <div data-settings-pane {...rest} className="h-full overflow-y-auto">
      <div className="w-full max-w-[776px] px-7 pt-[17px] pb-4">
        {above}
        <div data-settings-head className={cn('flex min-h-8 flex-wrap items-center gap-x-4 gap-y-2', close ? 'mb-2' : 'mb-3')}>
          <div className="min-w-0 flex-1">
            <h2 className="truncate text-page text-fg">{title}</h2>
            {hint !== undefined && <p className="mt-1 text-secondary text-fg-muted">{hint}</p>}
          </div>
          {aside}
        </div>
        {children}
      </div>
    </div>
  )
}

/**
 * A field's own copy of a value it edits, committed on blur rather than on
 * every keystroke.
 *
 * Re-seeded when the value changes underneath it - a restart, a Clear button,
 * another surface writing the same setting - by adjusting state during render,
 * which is what React documents for this. An effect would paint one frame of a
 * stale draft first and would be a cascading render besides.
 */
export function useDraft(value: string): [string, (next: string) => void, () => void] {
  const [draft, setDraft] = useState(value)
  const [seen, setSeen] = useState(value)
  if (seen !== value) {
    setSeen(value)
    setDraft(value)
  }
  return [draft, setDraft, () => setDraft(value)]
}

/**
 * One group of settings: a region of the page, set off from the one above by a
 * line. Untitled, its title names it only for a screen reader.
 */
export function Group({
  name,
  title,
  heading = title,
  hint,
  aside,
  untitled = false,
  close = false,
  children
}: {
  name: string
  title: string
  /** The title as it is drawn, where a part of it is set apart: a computer's name. */
  heading?: ReactNode | undefined
  hint?: ReactNode | undefined
  /** At the heading's right: the group's one action, or a note on all of it. */
  aside?: ReactNode | undefined
  untitled?: boolean | undefined
  /** Its rows are nearer each other: a run of small numbers. */
  close?: boolean | undefined
  children?: ReactNode
}): JSX.Element {
  const headingId = useId()
  return (
    <section data-settings-group={name} data-settings-close={close ? '' : undefined} {...(untitled ? { 'aria-label': title } : { 'aria-labelledby': headingId })}>
      {/* Between two groups, never under the page's own title. */}
      <div aria-hidden className="island-rule my-[10px] [[data-settings-head]+section>&]:hidden [[data-settings-host-away]+section>&]:hidden" />
      {!untitled && (
        <header className="flex min-h-7 flex-wrap items-center justify-between gap-x-4">
          <h3 id={headingId} className="text-heading text-fg">
            {heading}
          </h3>
          {aside !== undefined && <div className="text-body text-fg-muted">{aside}</div>}
        </header>
      )}
      {hint !== undefined && <p className="mb-1 text-secondary text-fg-muted">{hint}</p>}
      {children}
    </section>
  )
}

/** Label and the line under it on the left, the control on the right, under them where it is narrow. */
export function Row({
  label,
  hint,
  children
}: {
  label: ReactNode
  hint?: ReactNode | undefined
  children?: ReactNode
}): JSX.Element {
  const result = useContext(SettingResultContext)
  const Icon = result?.icon
  const named = typeof label === 'string' ? <Marked text={label} /> : label
  return (
    <div className="flex min-h-[38px] flex-wrap items-center justify-between gap-x-4 gap-y-1 py-[5px] @[640px]:py-px [[data-settings-close]_&]:min-h-[34px]">
      <div className="flex min-w-[180px] flex-1 items-center gap-2.5">
        {Icon !== undefined && <Icon width={15} height={15} className="shrink-0 text-fg-muted" />}
        <div className="min-w-0 flex-1">
          {result === null ? (
            <p className="text-body text-fg">{named}</p>
          ) : (
            <div className="flex flex-wrap items-baseline gap-x-2.5">
              <button type="button" data-settings-result-name onClick={result.onOpen} className="max-w-full text-left text-body text-fg">
                {named}
              </button>
              {result.computer !== undefined && (
                <span data-settings-result-computer className="text-secondary text-fg-muted">
                  {result.computer}
                </span>
              )}
            </div>
          )}
          {hint !== undefined && <p className="text-secondary text-fg-muted">{typeof hint === 'string' ? <Marked text={hint} /> : hint}</p>}
        </div>
      </div>
      {children !== undefined && <div className={cn('flex min-w-0 items-center justify-end gap-2', result !== null && 'pl-[25px] @[640px]:pl-0')}>{children}</div>}
    </div>
  )
}

/** A setting's words: in a result of the search, with what was typed standing out. */
export function Marked({ text }: { text: string }): ReactNode {
  const terms = useContext(SettingResultContext)?.terms ?? []
  return matchedParts(text, terms).map(({ text: part, matched }, at) =>
    matched ? (
      <mark key={at} className="bg-transparent font-medium text-fg underline underline-offset-[3px]">
        {part}
      </mark>
    ) : (
      part
    )
  )
}

/** Brings what it is given to on screen and focuses it once, where it is the setting a result led to. */
export function useArrival<T extends HTMLElement>(id: string | undefined): RefObject<T | null> {
  const { arrive } = useContext(SettingsPlaceContext)
  const ref = useRef<T>(null)
  useEffect(() => {
    if (id === undefined || arrive?.(id) !== true) return
    ref.current?.scrollIntoView({ block: 'center' })
    ref.current?.focus({ preventScroll: true })
  }, [id, arrive])
  return ref
}

/** A setting's place on its page, by its id: where a link or a result of the search leads. */
export function RowPlace({ id, children }: { id: string; children: ReactNode }): JSX.Element {
  return (
    <div
      ref={useArrival<HTMLDivElement>(id)}
      data-settings-row={id}
      tabIndex={-1}
      className="-mx-2.5 rounded-raised px-2.5 transition-colors focus:bg-chosen focus:outline-none"
    >
      {children}
    </div>
  )
}

/** Why a page's values are Unknown: the computer that keeps them cannot be reached. The rows keep their places. */
export function ReachNotice({ name }: { name: string }): JSX.Element {
  const { onOpen } = useContext(SettingsPlaceContext)
  return (
    <div
      role="status"
      data-settings-host-away={name}
      className="mb-2 flex flex-wrap items-center gap-x-2.5 gap-y-1 rounded-field bg-fill-faint px-3 py-2 text-body text-fg"
    >
      <WarnIcon width={14} height={14} className="shrink-0 text-danger" />
      <span className="min-w-0 flex-1">Can’t connect to {name}.</span>
      {onOpen !== undefined && (
        <Button kind="quiet" size="sm" onClick={() => onOpen('computers')}>
          Computers & phones
        </Button>
      )}
    </div>
  )
}

/** What a value whose host cannot be read shows in its control's place: never a default. */
export function UnknownValue(): JSX.Element {
  return (
    <span data-settings-unknown className="text-body text-fg-subtle">
      Unknown
    </span>
  )
}

export function Actions({ children }: { children: ReactNode }): JSX.Element {
  return <div className="mt-2 flex flex-wrap gap-2">{children}</div>
}

/**
 * The resolved-status line: a tone dot and a sentence, not a paragraph.
 *
 * Takes further `data-*` attributes so a group with more than one thing to say
 * can name *which* of its states this sentence is - the tone alone cannot,
 * since two different outcomes can honestly share one. `data-settings-verdict`
 * stays the tone in every group, so a driver reads the two together.
 */
export function Verdict({
  tone,
  text,
  ...rest
}: { tone: 'ok' | 'warn' | 'todo'; text: string } & Record<
  `data-${string}`,
  unknown
>): JSX.Element {
  return (
    <p
      data-settings-verdict={tone}
      {...rest}
      className="flex items-center gap-2 text-body text-fg"
    >
      <span
        className={cn(
          'grid size-4 shrink-0 place-items-center rounded-full bg-fill',
          tone === 'ok' ? 'text-success' : tone === 'warn' ? 'text-warn' : 'text-fg-muted'
        )}
      >
        {tone === 'ok' ? (
          <CheckIcon width={9} height={9} />
        ) : tone === 'warn' ? (
          <WarnIcon width={9} height={9} />
        ) : null}
      </span>
      {text}
    </p>
  )
}

/** A machine fact: a label and a mono value that can be selected. */
export function Fact({ label, children }: { label: string; children: ReactNode }): JSX.Element {
  return (
    <div className="grid min-h-[26px] grid-cols-[116px_minmax(0,1fr)] items-center">
      <dt className="text-body text-fg-muted">{label}</dt>
      <dd className="truncate font-mono text-code text-fg select-text">{children}</dd>
    </div>
  )
}

/**
 * A bounded integer: a step down, the number, a step up. The number can be
 * typed over too, and is brought inside its bounds when it is left.
 */
export function Stepper({
  value,
  min,
  max,
  label,
  disabled = false,
  onChange,
  ...rest
}: {
  value: number
  min: number
  max: number
  label: string
  disabled?: boolean | undefined
  onChange: (value: number) => void
} & Record<`data-${string}`, unknown>): JSX.Element {
  return (
    <div {...rest} className="flex items-center gap-0.5">
      <StepButton label={`Decrease ${label.toLowerCase()}`} glyph="−" disabled={disabled || value <= min} onClick={() => onChange(Math.max(min, value - 1))} />
      <NumberInput
        value={value}
        min={min}
        max={max}
        label={label}
        disabled={disabled}
        onCommit={onChange}
        className="h-6 w-[38px] rounded-small bg-transparent text-center font-mono text-code text-fg tabular-nums outline-none hover:bg-fill-faint focus:bg-fill disabled:text-off"
      />
      <StepButton label={`Increase ${label.toLowerCase()}`} glyph="+" disabled={disabled || value >= max} onClick={() => onChange(Math.min(max, value + 1))} />
    </div>
  )
}

export function StepButton({
  label,
  glyph,
  disabled,
  onClick
}: {
  label: string
  glyph: string
  disabled: boolean
  onClick: () => void
}): JSX.Element {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className={cn(iconButtonClass('row'), 'text-[17px] leading-none font-light text-fg')}
    >
      {glyph}
    </button>
  )
}

/**
 * A number too large for a stepper, committed on blur or Enter rather than per
 * keystroke - typing "25000" through a live write would ask for 2, then 25,
 * then 250, and every one of those is a scrollback truncation.
 */
export function NumberField({
  value,
  min,
  max,
  label,
  onCommit,
  ...rest
}: {
  value: number
  min: number
  max: number
  label: string
  onCommit: (value: number) => void
} & Record<`data-${string}`, unknown>): JSX.Element {
  return (
    <NumberInput
      {...rest}
      value={value}
      min={min}
      max={max}
      label={label}
      onCommit={onCommit}
      className={cn(FIELD, 'h-[30px] w-[92px] text-right font-mono text-code tabular-nums')}
    />
  )
}

function NumberInput({
  value,
  min,
  max,
  label,
  onCommit,
  ...rest
}: {
  value: number
  min: number
  max: number
  label: string
  disabled?: boolean | undefined
  onCommit: (value: number) => void
  className: string
} & Record<`data-${string}`, unknown>): JSX.Element {
  const [draft, setDraft, reset] = useDraft(String(value))

  const commit = (): void => {
    const parsed = Number.parseInt(draft, 10)
    if (!Number.isFinite(parsed)) {
      reset()
      return
    }
    const clamped = Math.min(max, Math.max(min, parsed))
    setDraft(String(clamped))
    if (clamped !== value) onCommit(clamped)
  }

  return (
    <input
      type="text"
      inputMode="numeric"
      aria-label={label}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') commit()
        if (e.key === 'Escape') reset()
      }}
      {...rest}
    />
  )
}

/**
 * A native `<select>` in a field. Native and not a listbox of our own for the same reason: a
 * driver sets it through `HTMLSelectElement.prototype.value`, and a div cannot
 * be set that way.
 */
export function Select({
  value,
  onChange,
  label,
  children,
  ...rest
}: {
  value: string
  onChange: (value: string) => void
  label: string
  children: ReactNode
} & Record<`data-${string}`, unknown>): JSX.Element {
  return (
    <select
      value={value}
      aria-label={label}
      onChange={(e) => onChange(e.target.value)}
      {...rest}
      className="field h-[30px] max-w-[220px] min-w-0 cursor-pointer appearance-none truncate px-2.5 text-[13px] focus:outline-none"
    >
      {children}
    </select>
  )
}

/** A button in a settings row: ordinary, or with `primary` the main one (DESIGN.md 4). */
export function Action({
  children,
  onClick,
  disabled = false,
  primary = false,
  ...rest
}: {
  children: ReactNode
  onClick: () => void
  disabled?: boolean
  primary?: boolean
  title?: string | undefined
} & Record<`data-${string}`, unknown>): JSX.Element {
  return (
    <Button kind={primary ? 'main' : 'plain'} onClick={onClick} disabled={disabled} {...rest}>
      {children}
    </Button>
  )
}
