import type { JSX } from 'react'
import {
  TERMINAL_CURSOR_STYLES,
  TERMINAL_TEXT_SMOOTHINGS,
  TERMINAL_FONT_SIZE,
  TERMINAL_SCROLLBACK,
  type TerminalCursorStyle,
  type TerminalTextSmoothing
} from '@floti/core/types'
import { cn } from '../../lib/cn'
import { homeWindow } from '../../lib/ownWindow'
import { isMac } from '../../lib/platform'
import { TextInput } from '../Field'
import { Segmented } from '../Segmented'
import { Action, Divider, Group, NumberField, Row, Stepper, useDraft } from '../SettingsKit'
import { Switch } from '../Switch'
import type { TerminalSettings, SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, type SettingRow } from './rows'

export const TERMINAL_ROWS: readonly SettingRow[] = [
  {
    id: 'terminalFontFamily',
    keys: ['terminalFontFamily'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalFontFamily'),
    draw: ({ terminal, onTerminalChange }) => <FontRow terminal={terminal} onChange={onTerminalChange} />
  },
  {
    id: 'terminalFontSize',
    keys: ['terminalFontSize'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalFontSize'),
    draw: ({ terminal, onTerminalChange: onChange }) => (
      <Row label={labelOf('terminalFontSize')} hint={hintOf('terminalFontSize')}>
        <Stepper
          value={terminal.terminalFontSize}
          min={TERMINAL_FONT_SIZE.min}
          max={TERMINAL_FONT_SIZE.max}
          label="Terminal font size"
          data-settings-terminal-size={String(terminal.terminalFontSize)}
          onChange={(terminalFontSize) => onChange({ terminalFontSize })}
        />
      </Row>
    )
  },
  {
    id: 'terminalTextSmoothing',
    keys: ['terminalTextSmoothing'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalTextSmoothing'),
    draw: ({ terminal, onTerminalChange: onChange }) => (
      <Row label={labelOf('terminalTextSmoothing')} hint={hintOf('terminalTextSmoothing')}>
        <Segmented
          label={labelOf('terminalTextSmoothing')}
          mark="data-settings-terminal-smoothing"
          options={TERMINAL_TEXT_SMOOTHINGS.map((smoothing) => ({ id: smoothing, name: SMOOTHING_LABEL[smoothing] }))}
          chosen={terminal.terminalTextSmoothing}
          onChoose={(terminalTextSmoothing) => onChange({ terminalTextSmoothing })}
        />
      </Row>
    )
  },
  {
    id: 'terminalCursorStyle',
    keys: ['terminalCursorStyle'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalCursorStyle'),
    draw: ({ terminal, onTerminalChange: onChange }) => (
      <Row label={labelOf('terminalCursorStyle')} hint={hintOf('terminalCursorStyle')}>
        <Segmented
          label="Cursor style"
          mark="data-settings-terminal-cursor"
          options={TERMINAL_CURSOR_STYLES.map((style) => ({ id: style, name: CURSOR_LABEL[style] }))}
          chosen={terminal.terminalCursorStyle}
          onChoose={(terminalCursorStyle) => onChange({ terminalCursorStyle })}
        />
      </Row>
    )
  },
  {
    id: 'terminalCursorBlink',
    keys: ['terminalCursorBlink'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalCursorBlink'),
    draw: ({ terminal, onTerminalChange: onChange }) => (
      <Row label={labelOf('terminalCursorBlink')} hint={hintOf('terminalCursorBlink')}>
        <span data-settings-terminal-blink={String(terminal.terminalCursorBlink)}>
          <Switch
            on={terminal.terminalCursorBlink}
            onChange={(terminalCursorBlink) => onChange({ terminalCursorBlink })}
            label="Blink the terminal cursor"
          />
        </span>
      </Row>
    )
  },
  {
    id: 'terminalScrollback',
    keys: ['terminalScrollback'],
    page: 'terminal',
    group: 'Terminal',
    label: labelOf('terminalScrollback'),
    draw: ({ terminal, onTerminalChange: onChange }) => (
      <Row label={labelOf('terminalScrollback')} hint={hintOf('terminalScrollback')}>
        <NumberField
          value={terminal.terminalScrollback}
          min={TERMINAL_SCROLLBACK.min}
          max={TERMINAL_SCROLLBACK.max}
          label="Scrollback lines"
          data-settings-terminal-scrollback={String(terminal.terminalScrollback)}
          onCommit={(terminalScrollback) => onChange({ terminalScrollback })}
        />
      </Row>
    )
  }
]

/** Settings > Terminal: how terminals look on this computer. Their colors are fixed in every theme (DESIGN.md 6). */
export function TerminalPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { terminal, terminalFontStack: fontStack } = data
  const draw = drawerOf(TERMINAL_ROWS, data)
  return (
    <Group name="terminal" title="Terminal">
      {draw('terminalFontFamily')}

      <Divider />

      {draw('terminalFontSize')}

      <Divider />

      {/* A Mac smooths all text in gray, so there is nothing to choose. */}
      {!isMac() && (
        <>
          {draw('terminalTextSmoothing')}

          <Divider />
        </>
      )}

      {draw('terminalCursorStyle')}

      <Divider />

      {draw('terminalCursorBlink')}

      <Divider />

      {draw('terminalScrollback')}

      {/* Plain DOM at the chosen font, not an xterm instance: the point is to
          see the choice before any terminal repaints, and a second terminal in
          the settings pane would be a second pty to own. The ground and the
          foreground are the terminal's own fixed pair (DESIGN.md par. 6), which
          is why they are hex here - the same exception a session's terminal takes. */}
      <div
        data-settings-terminal-preview
        // `lineHeight: normal` rather than a ratio of the point size, because
        // that is what a terminal row actually is: xterm measures a span in the
        // configured font and takes its box, so 14px type sits on 19px rows.
        // Pinning the rows to the point size instead would squash the preview
        // and pull the box-drawing apart at exactly the size it is meant to
        // show off.
        style={{
          fontFamily: fontStack,
          fontSize: `${String(terminal.terminalFontSize)}px`,
          lineHeight: 'normal'
        }}
        className="mt-3 overflow-x-auto rounded-field bg-terminal px-3 py-2.5 text-terminal-fg select-text"
      >
        {/* On a layer with no ground of its own Chromium smooths text in gray. */}
        <div className={cn(terminal.terminalTextSmoothing === 'gray' && 'will-change-transform')}>
          {PREVIEW_LINES.map((line) => (
            <div key={line} className="whitespace-pre">
              {line}
            </div>
          ))}
        </div>
      </div>
      <p className="mt-1.5 text-meta leading-[1.5] text-fg-subtle">
        Terminals use these colors in every theme.
      </p>
    </Group>
  )
}

const CURSOR_LABEL: Record<TerminalCursorStyle, string> = {
  block: 'Block',
  underline: 'Underline',
  bar: 'Bar'
}

const SMOOTHING_LABEL: Record<TerminalTextSmoothing, string> = {
  color: 'Color',
  gray: 'Gray'
}

/**
 * What the preview well renders.
 *
 * Box-drawing, block elements and the letters that are told apart only by their
 * shapes, because those are what a font chosen for its letterforms drops or
 * gets wrong - and Claude Code's whole interface is box-drawing.
 *
 * The rules are built from the body's own length rather than typed out: a
 * hand-counted box is exactly the kind of thing that goes one character out and
 * then looks like a rendering bug in the font someone is evaluating.
 */
const PREVIEW_BODY = '  0O1lI  {}[]  <=>  ~-  ░▒▓█  The quick brown fox  '
const PREVIEW_LINES = [
  `╭${'─'.repeat(PREVIEW_BODY.length)}╮`,
  `│${PREVIEW_BODY}│`,
  `╰${'─'.repeat(PREVIEW_BODY.length)}╯`
]

/**
 * The font family row, with the "you do not have that font" hint.
 *
 * The hint is a courtesy, not a guard. Whatever is typed here is put *in front
 * of* the built-in stack rather than replacing it, so a font this machine does
 * not have simply never wins a glyph - and a font that has letters but no
 * box-drawing loses only the box-drawing. That is what makes the field safe to
 * leave open rather than restricting it to a list.
 */
function FontRow({
  terminal,
  onChange
}: {
  terminal: TerminalSettings
  onChange: (patch: Partial<TerminalSettings>) => void
}): JSX.Element {
  const saved = terminal.terminalFontFamily ?? ''
  const [draft, setDraft, reset] = useDraft(saved)

  const commit = (): void => {
    const next = draft.trim()
    if (next === saved) return
    onChange({ terminalFontFamily: next === '' ? null : next })
  }

  return (
    <Row label={labelOf('terminalFontFamily')} hint={hintOf('terminalFontFamily')}>
      <div className="flex flex-col items-end gap-1.5">
        <div className="flex items-center gap-2">
          <TextInput
            mono
            data-settings-terminal-font={saved}
            aria-label="Terminal font family"
            placeholder="Default fonts"
            spellCheck={false}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={commit}
            onKeyDown={(e) => {
              if (e.key === 'Enter') commit()
              if (e.key === 'Escape') reset()
            }}
            className="h-[30px] w-[190px]"
          />
          <Action
            data-settings-terminal-font-clear
            onClick={() => onChange({ terminalFontFamily: null })}
            disabled={terminal.terminalFontFamily === null}
            title={
              terminal.terminalFontFamily === null
                ? 'Already using the default fonts'
                : 'Restore default fonts'
            }
          >
            Clear
          </Action>
        </div>
        {terminal.terminalFontFamily !== null && !fontInstalled(terminal.terminalFontFamily) && (
          <p
            data-settings-terminal-font-missing={terminal.terminalFontFamily}
            className="max-w-[280px] text-right text-meta leading-[1.5] text-warn"
          >
            {terminal.terminalFontFamily} is not installed on this PC. Terminals use the default
            fonts.
          </p>
        )}
      </div>
    </Row>
  )
}

/**
 * Whether this machine can actually draw that family.
 *
 * Measured, not asked. `document.fonts.check('14px "Whatever"')` is the obvious
 * call and it does not answer this question: the font set it reports on is the
 * document's `@font-face` rules, so a family it has never heard of comes back
 * **true** - verified on Chromium 2026-08-11, where a deliberately nonsense
 * name passed. What does answer it is the oldest trick there is: render a probe
 * string with the family in front of a fallback and again with the fallback
 * alone. A family that resolves changes the width; one that does not cannot.
 *
 * Two fallbacks with very different metrics, because one comparison would call
 * a font missing if it happened to match that fallback's advance exactly. At
 * 72px a real difference is tens of pixels, so this is not a close call.
 *
 * Cached: the answer cannot change while the window is open, and this runs on
 * every render of the row.
 */
const installedFonts = new Map<string, boolean>()

function fontInstalled(family: string): boolean {
  const cached = installedFonts.get(family)
  if (cached !== undefined) return cached

  let answer = true
  const context = homeWindow().document.createElement('canvas').getContext('2d')
  if (context !== null) {
    const width = (font: string): number => {
      context.font = font
      return context.measureText('MWMWiill 0123').width
    }
    answer = ['monospace', 'serif', 'sans-serif'].some(
      (fallback) => width(`72px "${family}", ${fallback}`) !== width(`72px ${fallback}`)
    )
  }
  installedFonts.set(family, answer)
  return answer
}
