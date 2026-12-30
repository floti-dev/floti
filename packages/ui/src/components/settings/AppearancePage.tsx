import { Fragment, useState, type JSX } from 'react'
import {
  ACCENT_SWATCHES,
  canvasOf,
  CORNER_RADIUS,
  DEFAULT_THEME_ID,
  DENSITY_MODES,
  deriveAccent,
  deriveMessage,
  GREY_MESSAGES,
  type MessageColor,
  PANE_GAP,
  type Density,
  type ThemeDefinition,
  type ThemeKind,
  type ThemeState,
  type ThemeTokens
} from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { Segmented } from '../Segmented'
import { Group, Row, RowPlace, SettingsPage, Stepper } from '../SettingsKit'
import { CheckIcon, FolderIcon } from '../icons'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, SwitchRow, type SettingRow } from './rows'

const MATCH_SYSTEM = 'Match system appearance'

/** The name of the theme on screen, and of the one chosen for a kind. */
const shownTheme: NonNullable<SettingRow['value']> = ({ themeState }) => themeState?.applied.name
const themeNamed =
  (slot: 'themeDark' | 'themeLight'): NonNullable<SettingRow['value']> =>
  ({ themes, appearance }) =>
    themes?.themes.find(({ id }) => id === appearance[slot])?.name

export const APPEARANCE_ROWS: readonly SettingRow[] = [
  { id: 'theme', keys: ['theme'], page: 'appearance', group: 'Appearance', label: labelOf('theme'), names: ['color scheme', 'dark mode', 'light mode', 'custom themes'], value: shownTheme },
  { id: 'themeDark', keys: ['themeDark'], page: 'appearance', group: 'Appearance', label: labelOf('themeDark'), names: ['color scheme', 'dark mode'], place: 'theme', value: themeNamed('themeDark') },
  { id: 'themeLight', keys: ['themeLight'], page: 'appearance', group: 'Appearance', label: labelOf('themeLight'), names: ['color scheme', 'light mode'], place: 'theme', value: themeNamed('themeLight') },
  {
    id: 'matchSystem',
    keys: ['theme'],
    page: 'appearance',
    group: 'Appearance',
    label: MATCH_SYSTEM,
    names: ['Use system appearance', 'Follow the system', 'theme', 'dark mode', 'light mode'],
    draw: ({ appearance: { theme }, onAppearanceChange, themeState }) => (
      <SwitchRow
        label={MATCH_SYSTEM}
        mark="data-settings-theme-follow"
        on={theme === 'system'}
        // Off keeps the theme on screen, so the click changes nothing there: it
        // only stops the system's next change moving it.
        onChange={(on) => onAppearanceChange({ theme: on ? 'system' : (themeState?.resolved ?? 'dark') })}
      />
    )
  },
  {
    id: 'paneGap',
    keys: ['paneGap'],
    page: 'appearance',
    group: 'Appearance',
    label: labelOf('paneGap'),
    names: ['Space between panels', 'gap', 'margin'],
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
    names: ['rounded corners'],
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
    names: ['Density', 'compact', 'comfortable'],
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
    names: ['Accent', 'highlight'],
    draw: ({ appearance: settings, onAppearanceChange: onChange, themes, themeState: state }) => {
      const all = themes?.themes ?? []
      const showing = state?.applied ?? null
      return (
        <Row label={labelOf('accentColor')} hint={hintOf('accentColor')}>
          <div role="radiogroup" aria-label={labelOf('accentColor')} className="flex flex-wrap items-center gap-[11px] pr-1">
            <AccentSwatch
              name="Theme default"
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
    names: ['Your messages', 'message color', 'bubble'],
    draw: ({ appearance: settings, onAppearanceChange: onChange, themes, themeState: state }) => {
      const all = themes?.themes ?? []
      return (
        <Row label={labelOf('messageColor')} hint={hintOf('messageColor')}>
          <div role="radiogroup" aria-label={labelOf('messageColor')} className="flex flex-wrap items-center gap-[11px] pr-1">
            {[{ name: 'Theme default', hex: null }, { name: 'Gray', hex: GREY_MESSAGES }, ...ACCENT_SWATCHES].map(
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
 * Settings > Appearance: the theme, its colors and the window's shape.
 *
 * A dark theme and a light one are chosen (`themeDark`, `themeLight`), and
 * `theme` says which is on screen: one of them, or whichever the system is in.
 * So a preview sets the theme of its own kind, and, while the system is not
 * matched, puts it on screen too. While it is, both chosen ones are marked.
 */
export function AppearancePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { appearance: settings, onAppearanceChange: onChange, themes, themeState: state } = data
  const [customOpen, setCustomOpen] = useState(false)
  const draw = drawerOf(APPEARANCE_ROWS, data)
  const all = themes?.themes ?? []
  const follow = settings.theme === 'system'
  const showing = state?.applied ?? null

  // The theme each kind shows: the one chosen, or the built-in standing in for
  // one that is not there, as `resolveTheme` has it.
  const chosenOf = (kind: ThemeKind): string | undefined => {
    const wanted = kind === 'dark' ? settings.themeDark : settings.themeLight
    return (all.find((t) => t.id === wanted) ?? all.find((t) => t.id === DEFAULT_THEME_ID[kind]))?.id
  }
  const pick = (theme: ThemeDefinition): void => {
    const slot = theme.kind === 'dark' ? { themeDark: theme.id } : { themeLight: theme.id }
    onChange(follow ? slot : { ...slot, theme: theme.kind })
  }

  const problems = [
    ...(themes?.errors ?? []),
    ...all.flatMap((t) => t.problems.map((message) => ({ file: t.file ?? t.id, message })))
  ]

  return (
    <SettingsPage
      section="appearance"
      aside={
        <Button
          kind="quiet"
          className="-mr-2"
          aria-expanded={customOpen}
          data-settings-custom-themes
          icon={<FolderIcon width={14} height={14} />}
          onClick={() => setCustomOpen((open) => !open)}
        >
          Custom themes
        </Button>
      }
    >
      <Group name="appearance" title="Appearance" untitled>
        {customOpen && <CustomThemes data={data} />}
        <RowPlace id="theme">
          <div
            role="radiogroup"
            aria-label={labelOf('theme')}
            data-settings-theme={settings.theme}
            className="grid grid-cols-[repeat(auto-fill,minmax(min(118px,45%),1fr))] gap-3 pb-1.5"
          >
            {all.map((theme) => (
              <ThemeCard
                key={theme.id}
                theme={theme}
                showing={showing?.id === theme.id}
                slot={follow && chosenOf(theme.kind) === theme.id ? theme.kind : null}
                onPick={() => pick(theme)}
              />
            ))}
          </div>
        </RowPlace>
        {problems.length > 0 && (
          <ul data-settings-theme-problems={problems.length} className="my-2 space-y-1 rounded-field bg-notice-warn px-3 py-2 text-secondary">
            {problems.map((problem, index) => (
              <li key={`${problem.file}:${String(index)}`} className="flex gap-2">
                <span className="shrink-0 font-mono text-meta text-warn">{problem.file}</span>
                <span className="min-w-0 text-fg-muted">{problem.message}</span>
              </li>
            ))}
          </ul>
        )}
        {draw('matchSystem')}
        {draw('accentColor')}
        {draw('messageColor')}
      </Group>
      <Group name="spacing" title="Spacing" untitled>
        {draw('density')}
        {draw('paneGap')}
        {draw('cornerRadius')}
      </Group>
    </SettingsPage>
  )
}

/** Where the user's own themes are, and a copy of the one on screen to start one from. */
function CustomThemes({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { themes, themeState, onOpenThemesFolder, onDuplicateTheme } = data
  const showing = themeState?.applied ?? null
  return (
    <div data-settings-custom-themes-open className="mb-3 rounded-field bg-fill-faint px-3 py-2">
      <Row label="Save themes as JSON files here.">
        <Button
          data-settings-theme-duplicate={showing?.id ?? ''}
          disabled={showing === null}
          onClick={() => {
            if (showing !== null) onDuplicateTheme(showing.id)
          }}
        >
          Duplicate {showing?.name ?? 'theme'}
        </Button>
        <Button data-settings-themes-open onClick={onOpenThemesFolder}>
          Open folder
        </Button>
      </Row>
      <p data-settings-themes-dir title={themes?.dir} className="truncate font-mono text-code text-fg-muted select-text">
        {themes?.dir ?? 'Loading…'}
      </p>
    </div>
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

/** One theme: a miniature of the window in its own colors, its name, and a check while it is chosen. */
function ThemeCard({
  theme,
  showing,
  slot,
  onPick
}: {
  theme: ThemeDefinition
  showing: boolean
  /** The system's appearance it is chosen for, while that is matched. */
  slot: ThemeKind | null
  onPick: () => void
}): JSX.Element {
  const chosen = showing || slot !== null
  return (
    <button
      type="button"
      role="radio"
      aria-checked={showing}
      data-settings-theme-card={theme.id}
      title={theme.file === null ? 'Built in' : `From ${theme.file}`}
      onClick={onPick}
      className="group min-w-0 text-left"
    >
      <ThemePreview tokens={theme.tokens} kind={theme.kind} />
      <span className="flex min-w-0 items-center gap-2 px-0.5 pt-1.5">
        <span className={cn('truncate text-body transition-colors group-hover:text-fg', chosen ? 'text-fg' : 'text-fg-muted')}>{theme.name}</span>
        <span className="flex-1" />
        {slot !== null && (
          <span data-settings-theme-slot={slot} className="shrink-0 text-meta text-fg-muted">
            {slot === 'dark' ? 'Dark' : 'Light'}
          </span>
        )}
        {chosen && <CheckIcon width={14} height={14} className="shrink-0 text-fg" />}
      </span>
    </button>
  )
}

/** The window, small: the canvas, the sidebar's card with a session chosen in it, and a chat's. In the theme's own tokens. */
function ThemePreview({ tokens, kind }: { tokens: ThemeTokens; kind: ThemeKind }): JSX.Element {
  const { fg, accent } = tokens
  const muted = tokens['fg-muted']
  const chosen = deriveMessage(tokens, kind, GREY_MESSAGES)
  const bar = (x: number, y: number, width: number, fill: string): JSX.Element => <rect x={x} y={y} width={width} height="2" rx="1" fill={fill} />
  return (
    <svg data-theme-preview aria-hidden viewBox="0 0 126 65" width="100%" className="block rounded-raised bg-border p-px">
      <rect width="126" height="65" rx="6" fill={canvasOf(tokens)} />
      <rect x="5" y="5" width="35" height="55" rx="3" fill={tokens.bg} />
      <rect x="43" y="5" width="78" height="55" rx="3" fill={tokens.bg} />
      {bar(10, 11, 15, fg)}
      <rect x="8" y="19" width="29" height="8" rx="2" fill={chosen} />
      {[14, 10, 17, 13].map((width, at) => (
        <Fragment key={at}>
          <circle cx="12.5" cy={23 + at * 8} r="1.5" fill={at === 0 ? accent : muted} />
          {bar(17, 22 + at * 8, width, at === 0 ? fg : muted)}
        </Fragment>
      ))}
      {bar(49, 11, 19, fg)}
      <rect x="86" y="18" width="29" height="8" rx="3" fill={tokens.message} />
      {bar(90, 21, 21, fg)}
      <circle cx="51" cy="32" r="2" fill={accent} />
      {bar(56, 31, 45, fg)}
      {bar(56, 36, 34, muted)}
      {bar(56, 41, 20, muted)}
      <rect x="49" y="49" width="66" height="6" rx="2" fill={chosen} />
      <circle cx="111" cy="52" r="2" fill={accent} />
    </svg>
  )
}
