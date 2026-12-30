import type { JSX } from 'react'
import {
  ACCENT_SWATCHES,
  canvasOf,
  CORNER_RADIUS,
  DEFAULT_THEME_ID,
  DENSITY_MODES,
  deriveAccent,
  deriveMessage,
  GREY_MESSAGES,
  terminalLook,
  type MessageColor,
  PANE_GAP,
  type Density,
  type ThemeDefinition,
  type ThemeKind,
  type ThemeState,
  type ThemeTokens
} from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Checkbox } from '../Checkbox'
import { Segmented } from '../Segmented'
import { Action, Divider, Group, Row, Stepper } from '../SettingsKit'
import { CheckIcon } from '../icons'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, NOTHING, drawerOf, type SettingRow } from './rows'

export const APPEARANCE_ROWS: readonly SettingRow[] = [
  { id: 'theme', keys: ['theme'], page: 'appearance', group: 'Appearance', label: labelOf('theme') },
  { id: 'themeDark', keys: ['themeDark'], page: 'appearance', group: 'Appearance', label: labelOf('themeDark') },
  { id: 'themeLight', keys: ['themeLight'], page: 'appearance', group: 'Appearance', label: labelOf('themeLight') },
  {
    id: 'paneGap',
    keys: ['paneGap'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('paneGap'),
    draw: ({ appearance: settings, onAppearanceChange: onChange }) => (
      <Row label={labelOf('paneGap')} hint={hintOf('paneGap')}>
        <Stepper
          value={settings.paneGap}
          min={PANE_GAP.min}
          max={PANE_GAP.max}
          label={labelOf('paneGap')}
          data-settings-gap={String(settings.paneGap)}
          onChange={(paneGap) => onChange({ paneGap })}
        />
      </Row>
    )
  },
  {
    id: 'cornerRadius',
    keys: ['cornerRadius'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('cornerRadius'),
    draw: ({ appearance: settings, onAppearanceChange: onChange }) => (
      <Row label={labelOf('cornerRadius')} hint={hintOf('cornerRadius')}>
        <Stepper
          value={settings.cornerRadius}
          min={CORNER_RADIUS.min}
          max={CORNER_RADIUS.max}
          label={labelOf('cornerRadius')}
          data-settings-radius={String(settings.cornerRadius)}
          onChange={(cornerRadius) => onChange({ cornerRadius })}
        />
      </Row>
    )
  },
  {
    id: 'density',
    keys: ['density'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('density'),
    draw: ({ appearance: settings, onAppearanceChange: onChange }) => (
      <Row label={labelOf('density')} hint={hintOf('density')}>
        <Segmented
          label={labelOf('density')}
          mark="data-settings-density"
          options={DENSITY_MODES.map((mode) => ({ id: mode, name: DENSITY_LABEL[mode] }))}
          chosen={settings.density}
          onChoose={(density) => onChange({ density })}
        />
      </Row>
    )
  },
  {
    id: 'accentColor',
    keys: ['accentColor'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('accentColor'),
    draw: ({ appearance: settings, onAppearanceChange: onChange, themes, themeState: state }) => {
      const all = themes?.themes ?? []
      const showing = state?.applied ?? null
      return (
        <Row label={labelOf('accentColor')} hint={hintOf('accentColor')}>
          <div role="radiogroup" aria-label={labelOf('accentColor')} className="flex items-center gap-2.5 px-1">
            <AccentSwatch
              name={`${showing?.name ?? 'The theme'}'s own`}
              mark="theme"
              color={state === null ? null : themeAccent(all, state)}
              selected={settings.accentColor === null}
              onPick={() => onChange({ accentColor: null })}
            />
            {ACCENT_SWATCHES.map((swatch) => (
              <AccentSwatch
                key={swatch.hex}
                name={swatch.name}
                mark={swatch.hex}
                color={
                  showing === null
                    ? swatch.hex
                    : deriveAccent(showing.tokens, showing.kind, swatch.hex).accent
                }
                selected={settings.accentColor === swatch.hex}
                onPick={() => onChange({ accentColor: swatch.hex })}
              />
            ))}
          </div>
        </Row>
      )
    }
  },
  {
    id: 'messageColor',
    keys: ['messageColor'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('messageColor'),
    draw: ({ appearance: settings, onAppearanceChange: onChange, themes, themeState: state }) => {
      const all = themes?.themes ?? []
      const showing = state?.applied ?? null
      return (
        <Row label={labelOf('messageColor')} hint={hintOf('messageColor')}>
          <div role="radiogroup" aria-label={labelOf('messageColor')} className="flex items-center gap-2.5 px-1">
            {[{ name: `${showing?.name ?? 'The theme'}'s own`, hex: null }, { name: 'Grey', hex: GREY_MESSAGES }, ...ACCENT_SWATCHES].map(
              ({ name, hex }) => (
                <AccentSwatch
                  key={name}
                  name={name}
                  mark={hex ?? 'theme'}
                  color={state === null ? null : messageGround(all, state, settings.accentColor, hex)}
                  selected={settings.messageColor === hex}
                  onPick={() => onChange({ messageColor: hex })}
                />
              )
            )}
          </div>
        </Row>
      )
    }
  }
]

/**
 * Themes, shape and accent.
 *
 * Under the cards are **two slots and a switch**, not one choice: `themeDark`
 * and `themeLight` each name a theme, and `theme` says which slot is on
 * screen - one of them always, or whichever Windows is in. That is what lets
 * "Follow Windows" mean something once there is more than one theme of a kind,
 * and it is why the title bar's three-way toggle still works unchanged.
 *
 * So a card writes its **own kind's** slot. Following Windows, that is all it
 * does, and a card of the kind Windows is not in today is recorded for later -
 * which is why, while following, the two cards in the slots carry a tag saying
 * when each one shows: a click that changed nothing on screen still visibly
 * moved something. Not following, a card also pins the preference to its
 * kind, so whatever was clicked is what is on screen.
 *
 * The selected ring is on the theme the main process says is showing, never on
 * this pane's guess at it - a slot naming a deleted file resolves to a
 * built-in, and the ring says so.
 */
export function AppearancePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { appearance: settings, onAppearanceChange: onChange, themes, themeState: state, onOpenThemesFolder: onOpenFolder, onDuplicateTheme: onDuplicate } = data
  const draw = drawerOf(APPEARANCE_ROWS, data)
  const all = themes?.themes ?? []
  const follow = settings.theme === 'system'
  const showing = state?.applied ?? null

  // What each slot actually shows: its theme, or the built-in standing in for
  // one that is not there - the same rule `resolveTheme` applies.
  const slotTheme = (kind: ThemeKind): ThemeDefinition | undefined => {
    const wanted = kind === 'dark' ? settings.themeDark : settings.themeLight
    return all.find((t) => t.id === wanted) ?? all.find((t) => t.id === DEFAULT_THEME_ID[kind])
  }
  const dark = slotTheme('dark')
  const light = slotTheme('light')

  const pick = (theme: ThemeDefinition): void => {
    const slot = theme.kind === 'dark' ? { themeDark: theme.id } : { themeLight: theme.id }
    onChange(follow ? slot : { ...slot, theme: theme.kind })
  }

  const problems = [
    ...(themes?.errors ?? []),
    ...all.flatMap((t) => t.problems.map((message) => ({ file: t.file ?? t.id, message })))
  ]

  return (
    <Group name="appearance" title="Appearance">
      <div
        role="radiogroup"
        aria-label={labelOf('theme')}
        data-settings-theme={settings.theme}
        className="grid grid-cols-[repeat(auto-fill,minmax(164px,1fr))] gap-2.5 pt-1"
      >
        {all.map((theme) => (
          <ThemeCard
            key={theme.id}
            theme={theme}
            showing={showing?.id === theme.id}
            slot={
              !follow ? null : theme.id === dark?.id ? 'dark' : theme.id === light?.id ? 'light' : null
            }
            onPick={() => pick(theme)}
          />
        ))}
      </div>

      <label className="mt-3 flex items-center gap-2.5 text-body text-fg-muted">
        <Checkbox
          checked={follow}
          // Turning it off pins whatever is showing now, so the click changes
          // nothing on screen - it only stops the next Windows change moving it.
          onChange={() => onChange({ theme: follow ? (state?.resolved ?? 'dark') : 'system' })}
          label="Use system appearance"
          mark="data-settings-theme-follow"
        />
        <span>
          Match the system: {light?.name ?? 'the light theme'} or {dark?.name ?? 'the dark theme'}
        </span>
      </label>

      {problems.length > 0 && (
        <ul
          data-settings-theme-problems={problems.length}
          className="mt-3 space-y-1 rounded-field bg-notice-warn px-3 py-2 text-secondary"
        >
          {problems.map((problem, index) => (
            <li key={`${problem.file}:${String(index)}`} className="flex gap-2">
              <span className="shrink-0 font-mono text-meta text-warn">{problem.file}</span>
              <span className="min-w-0 text-fg-muted">{problem.message}</span>
            </li>
          ))}
        </ul>
      )}

      <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 py-1.5">
        <div className="min-w-[220px] flex-1">
          <p className="text-body text-fg">Your own themes</p>
          <p className="mt-0.5 text-meta leading-[1.5] text-fg-subtle">
            Each is a JSON file in this folder.
          </p>
          {/* Its own line, truncated from the left of nothing: a path wrapped
              mid-sentence breaks at whichever backslash the width lands on. */}
          <p
            data-settings-themes-dir
            title={themes?.dir}
            className="mt-1 truncate font-mono text-meta text-fg-muted select-text"
          >
            {themes?.dir ?? NOTHING}
          </p>
        </div>
        <div className="flex shrink-0 gap-2">
          <Action
            data-settings-theme-duplicate={showing?.id ?? ''}
            disabled={showing === null}
            onClick={() => {
              if (showing !== null) onDuplicate(showing.id)
            }}
          >
            Duplicate {showing?.name ?? 'theme'}
          </Action>
          <Action data-settings-themes-open onClick={onOpenFolder}>
            Open folder
          </Action>
        </div>
      </div>

      <div className="mt-2">
        {draw('paneGap')}

        <Divider />

        {draw('cornerRadius')}

        <Divider />

        {draw('density')}

        <Divider />

        {draw('accentColor')}

        <Divider />

        {draw('messageColor')}
      </div>
    </Group>
  )
}

const DENSITY_LABEL: Record<Density, string> = { comfortable: 'Comfortable', compact: 'Compact' }

/** What the user's messages would stand on with `chosen`, on the theme on screen in its accent of now. */
function messageGround(all: ThemeDefinition[], state: ThemeState, accent: string | null, chosen: MessageColor): string {
  const { id, kind, tokens: shown } = state.applied
  const own = all.find((t) => t.id === id)?.tokens ?? shown
  return deriveMessage(accent === null ? own : { ...own, ...deriveAccent(own, kind, accent) }, kind, chosen)
}

/**
 * The accent the theme on screen has of its own. Read from the listing rather
 * than from `state`, because with a chosen accent `state` carries the chosen
 * one - and this swatch is the way back to the other.
 */
function themeAccent(all: ThemeDefinition[], state: ThemeState): string {
  return all.find((t) => t.id === state.applied.id)?.tokens.accent ?? state.applied.tokens.accent
}

function AccentSwatch({
  name,
  mark,
  color,
  selected,
  onPick
}: {
  name: string
  mark: string
  color: string | null
  selected: boolean
  onPick: () => void
}): JSX.Element {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      aria-label={name}
      title={name}
      data-settings-accent={mark}
      onClick={onPick}
      // A theme colour, so an inline style - the value is data the main
      // process parsed and re-spelled, never a literal in this file.
      style={color === null ? undefined : { backgroundColor: color }}
      className={cn(
        'size-5 shrink-0 rounded-full ring-offset-2 ring-offset-surface transition-shadow',
        selected ? 'ring-[1.5px] ring-fg' : 'ring-1 ring-transparent hover:ring-border-strong'
      )}
    />
  )
}

/**
 * One theme as a card: a miniature of the window in that theme's own colours,
 * its name and kind, and - while following Windows - which slot it fills.
 */
function ThemeCard({
  theme,
  showing,
  slot,
  onPick
}: {
  theme: ThemeDefinition
  showing: boolean
  slot: ThemeKind | null
  onPick: () => void
}): JSX.Element {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={showing}
      data-settings-theme-card={theme.id}
      title={theme.file === null ? `${theme.name}, built in` : `${theme.name}, from ${theme.file}`}
      onClick={onPick}
      className={cn(
        'min-w-0 rounded-field p-1.5 text-left transition-colors',
        showing ? 'bg-chosen hover:bg-chosen-hover' : 'hover:bg-fill-faint active:bg-fill'
      )}
    >
      <ThemeSwatch tokens={theme.tokens} kind={theme.kind} />
      <span className="flex min-w-0 items-center gap-1.5 px-1 pt-2 pb-0.5">
        <span className="truncate text-control text-fg">{theme.name}</span>
        <span className="shrink-0 text-meta text-fg-subtle">
          {theme.kind === 'dark' ? 'Dark' : 'Light'}
        </span>
        <span className="flex-1" />
        {slot !== null && (
          <span
            data-settings-theme-slot={slot}
            className="shrink-0 text-meta text-fg-muted"
          >
            when {slot}
          </span>
        )}
        {showing && <CheckIcon width={12} height={12} className="shrink-0 text-accent" />}
      </span>
    </button>
  )
}

/**
 * The window, small: canvas, rail, the sidebar's card and two session panes whose
 * bodies are the terminal's ground under that theme, whichever is on screen.
 * Inline colours, from the theme's own parsed tokens; the ground of a terminal
 * that follows no theme is the stylesheet's.
 */
function ThemeSwatch({ tokens, kind }: { tokens: ThemeTokens; kind: ThemeKind }): JSX.Element {
  const terminal = terminalLook(tokens, kind)?.ground
  const card = { backgroundColor: tokens.bg, borderColor: tokens.border }
  const bar = (width: string, color: string): JSX.Element => (
    <span className="h-[3px] rounded-full" style={{ width, backgroundColor: color }} />
  )
  return (
    <span
      aria-hidden
      className="flex h-[78px] gap-[3px] overflow-hidden rounded-small p-[5px] ring-1 ring-border"
      style={{ backgroundColor: canvasOf(tokens) }}
    >
      <span className="flex w-[6px] shrink-0 flex-col gap-[3px] pt-px">
        <span className="h-[6px] rounded-xs" style={{ backgroundColor: tokens.accent }} />
        <span className="h-[6px] rounded-xs" style={{ backgroundColor: tokens['border-strong'] }} />
        <span className="h-[6px] rounded-xs" style={{ backgroundColor: tokens['border-strong'] }} />
      </span>
      <span
        className="flex w-[36px] shrink-0 flex-col gap-[4px] rounded-xs border px-[3px] py-[5px]"
        style={card}
      >
        {bar('70%', tokens['fg-subtle'])}
        {bar('90%', tokens.accent)}
        {bar('60%', tokens['fg-subtle'])}
        {bar('80%', tokens['fg-subtle'])}
      </span>
      {[1, 0.8].map((grow) => (
        <span
          key={grow}
          className="flex min-w-0 flex-col overflow-hidden rounded-xs border"
          style={{ ...card, flexGrow: grow, flexBasis: 0 }}
        >
          <span
            className="flex h-[10px] shrink-0 items-center px-[3px]"
            style={{ borderBottom: `1px solid ${tokens.border}` }}
          >
            <span className="h-[4px] w-[18px] rounded-xs" style={{ backgroundColor: tokens.active }} />
          </span>
          <span data-swatch-terminal className="flex-1 bg-terminal-fixed" style={{ backgroundColor: terminal }} />
        </span>
      ))}
    </span>
  )
}
