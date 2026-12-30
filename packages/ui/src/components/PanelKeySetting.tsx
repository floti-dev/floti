import { useEffect, useRef, useState, type JSX } from 'react'
import { DEFAULT_NEXT_SESSION_KEY, DEFAULT_PREVIOUS_SESSION_KEY, panelKeyIn, settingEntry, settingHint, speechKeyIn, speechKeyLabel } from '@floti/core/types'
import { isElement, useOwnWindow } from '../lib/ownWindow'
import { isMac } from '../lib/platform'
import { Action, Row } from './SettingsKit'

/** What is pressed while a new key is waited for. */
export interface PressHeard {
  /** The modifiers that are down, as the setting writes them: `Ctrl+Alt+`. */
  held: string
  /** The key just pressed, when it cannot be it. */
  refused: string | null
}

/** The settings that are a key pressed to choose it. */
export const KEY_SETTINGS = ['panelKey', 'nextSessionKey', 'previousSessionKey'] as const
export type KeySetting = (typeof KEY_SETTINGS)[number]

const standardKey = (setting: KeySetting | 'speechKey'): string => {
  switch (setting) {
    case 'panelKey':
      return panelKeyIn(null, isMac())
    case 'speechKey':
      return speechKeyIn(null, isMac())
    case 'nextSessionKey':
      return DEFAULT_NEXT_SESSION_KEY
    case 'previousSessionKey':
      return DEFAULT_PREVIOUS_SESSION_KEY
  }
}

/** Floti's keys, each as its setting has it: null for the standard one. */
export type KeyValues = Readonly<Record<KeySetting | 'speechKey', string | null>>

/** The keys that `setting` must not be: those of the others. */
export const keysBeside = (setting: KeySetting | 'speechKey', values: KeyValues): string[] =>
  ([...KEY_SETTINGS, 'speechKey'] as const).filter((each) => each !== setting).map((each) => values[each] ?? standardKey(each))

export interface PanelKeySettingProps {
  setting: KeySetting | 'speechKey'
  /** Null for the standard key. */
  value: string | null
  /** Floti's other keys that this one must not be. */
  taken: readonly string[]
  onChange: (next: string | null) => void
  /** Resolves to the next key pressed that can be it, or to null once it is given up, and says what is pressed until then. */
  record: (onHeard: (heard: PressHeard) => void) => Promise<string | null>
  /** Gives it up. */
  onGiveUp: () => void
}

/** One of Floti's own keys, changed by pressing another. */
export function PanelKeySetting({ setting, value, taken, onChange, record, onGiveUp }: PanelKeySettingProps): JSX.Element {
  const standard = standardKey(setting)
  const now = value ?? standard
  const [isRecording, setIsRecording] = useState(false)
  const [held, setHeld] = useState('')
  /** The last key pressed that cannot be it. */
  const [refused, setRefused] = useState<string | null>(null)
  // The standard key may be another of Floti's keys by now.
  const reset = (): void => {
    if (taken.includes(standard)) setRefused(standard)
    else onChange(null)
  }
  const view = useOwnWindow()
  const recording = useRef(false)
  const latest = useRef(onGiveUp)
  useEffect(() => {
    latest.current = onGiveUp
  })
  const end = (): void => {
    recording.current = false
    setIsRecording(false)
    setRefused(null)
  }
  useEffect(
    () => () => {
      if (recording.current) latest.current()
    },
    []
  )
  // A press anywhere else gives it up. One on the button does too, by its click.
  useEffect(() => {
    if (!isRecording) return undefined
    const giveUp = (event: PointerEvent): void => {
      if (!(isElement(event.target) && event.target.closest('[data-settings-panel-key]') !== null)) latest.current()
    }
    view.addEventListener('pointerdown', giveUp, { capture: true })
    return () => view.removeEventListener('pointerdown', giveUp, { capture: true })
  }, [isRecording, view])
  const start = (): void => {
    if (recording.current) return onGiveUp()
    recording.current = true
    setIsRecording(true)
    setRefused(null)
    setHeld('')
    record((heard) => {
      setHeld(heard.held)
      if (heard.refused !== null) setRefused(heard.refused)
    }).then(
      (key) => {
        end()
        if (key === null) return
        const next = key === standard ? null : key
        if (next !== value) onChange(next)
      },
      () => end()
    )
  }
  return (
    <Row label={settingEntry(setting).label} hint={settingHint(setting)}>
      <div className="flex items-center gap-2" aria-live="polite">
        {refused !== null && (
          <span role="status" title={`${speechKeyLabel(refused, isMac())} can’t be used`} className="text-secondary text-fg-muted">
            {setting === 'speechKey' ? `${speechKeyLabel(refused, isMac())} can’t be used` : 'Choose another key'}
          </span>
        )}
        {value !== null && !isRecording && (
          <Action data-settings-panel-key-reset onClick={reset}>
            Reset
          </Action>
        )}
        <Action data-settings-panel-key={now} title={isRecording ? undefined : 'Change'} onClick={start}>
          {isRecording ? (held === '' ? 'Press a key…' : `${speechKeyLabel(held, isMac())}…`) : speechKeyLabel(now, isMac())}
        </Action>
      </div>
    </Row>
  )
}
