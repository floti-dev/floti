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

export interface PanelKeySettingProps {
  setting: KeySetting | 'speechKey'
  /** Null for the standard key. */
  value: string | null
  onChange: (next: string | null) => void
  /** Resolves to the next key pressed that can be it, or to null once it is given up, and says what is pressed until then. */
  record: (onHeard: (heard: PressHeard) => void) => Promise<string | null>
  /** Gives it up. */
  onGiveUp: () => void
}

/** One of Floti's own keys, changed by pressing another. */
export function PanelKeySetting({ setting, value, onChange, record, onGiveUp }: PanelKeySettingProps): JSX.Element {
  const standard = standardKey(setting)
  const now = value ?? standard
  const [isRecording, setIsRecording] = useState(false)
  const [held, setHeld] = useState('')
  /** The last key pressed that cannot be it. */
  const [refused, setRefused] = useState<string | null>(null)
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
        {refused !== null && <span className="text-secondary text-fg-muted">{speechKeyLabel(refused, isMac())} can’t be used</span>}
        {value !== null && !isRecording && (
          <Action data-settings-panel-key-reset onClick={() => onChange(null)}>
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
