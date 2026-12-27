import { useEffect, useRef, useState, type JSX } from 'react'
import { DEFAULT_PANEL_KEY, panelKeyLabel, settingEntry, settingHint } from '@floti/core/types'
import { isMac } from '../lib/platform'
import { Action, Row } from './SettingsKit'

export interface PanelKeySettingProps {
  value: string
  onChange: (next: string) => void
  /** Resolves to the next key pressed that can be it, or to null once it is given up. */
  record: () => Promise<string | null>
  /** Gives it up. */
  onGiveUp: () => void
}

/** The panels' key, changed by pressing another. */
export function PanelKeySetting({ value, onChange, record, onGiveUp }: PanelKeySettingProps): JSX.Element {
  const [isRecording, setIsRecording] = useState(false)
  const recording = useRef(false)
  const latest = useRef(onGiveUp)
  useEffect(() => {
    latest.current = onGiveUp
  })
  const end = (): void => {
    recording.current = false
    setIsRecording(false)
  }
  useEffect(
    () => () => {
      if (recording.current) latest.current()
    },
    []
  )
  const start = (): void => {
    if (recording.current) return onGiveUp()
    recording.current = true
    setIsRecording(true)
    record().then(
      (key) => {
        end()
        if (key !== null && key !== value) onChange(key)
      },
      () => end()
    )
  }
  return (
    <Row label={settingEntry('panelKey').label} hint={settingHint('panelKey')}>
      <div className="flex items-center gap-2" aria-live="polite">
        {value !== DEFAULT_PANEL_KEY && !isRecording && (
          <Action data-settings-panel-key-reset onClick={() => onChange(DEFAULT_PANEL_KEY)}>
            Reset
          </Action>
        )}
        <Action data-settings-panel-key={value} title={isRecording ? undefined : 'Change'} onClick={start}>
          {isRecording ? 'Press a key…' : panelKeyLabel(value, isMac())}
        </Action>
      </div>
    </Row>
  )
}
