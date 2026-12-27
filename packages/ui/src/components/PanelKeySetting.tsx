import { useEffect, useRef, useState, type JSX } from 'react'
import { isPanelKey, panelKeyIn, panelKeyLabel, settingEntry, settingHint } from '@floti/core/types'
import { isElement, useOwnWindow } from '../lib/ownWindow'
import { isMac } from '../lib/platform'
import { Action, Row } from './SettingsKit'

export interface PanelKeySettingProps {
  /** Null for the standard key. */
  value: string | null
  onChange: (next: string | null) => void
  /** Resolves to the next key pressed, or to null once it is given up. */
  record: () => Promise<string | null>
  /** Gives it up. */
  onGiveUp: () => void
}

/** The panels' key, changed by pressing another. */
export function PanelKeySetting({ value, onChange, record, onGiveUp }: PanelKeySettingProps): JSX.Element {
  const [isRecording, setIsRecording] = useState(false)
  /** The key pressed last, when it cannot be it. */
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
    record().then(
      (key) => {
        end()
        if (key === null) return
        if (!isPanelKey(key)) return setRefused(key)
        const next = key === panelKeyIn(null, isMac()) ? null : key
        if (next !== value) onChange(next)
      },
      () => end()
    )
  }
  return (
    <Row label={settingEntry('panelKey').label} hint={settingHint('panelKey')}>
      <div className="flex items-center gap-2" aria-live="polite">
        {refused !== null && <span className="text-secondary text-fg-muted">{panelKeyLabel(refused, isMac())} can’t be used</span>}
        {value !== null && !isRecording && (
          <Action data-settings-panel-key-reset onClick={() => onChange(null)}>
            Reset
          </Action>
        )}
        <Action data-settings-panel-key={panelKeyIn(value, isMac())} title={isRecording ? undefined : 'Change'} onClick={start}>
          {isRecording ? 'Press a key…' : panelKeyLabel(panelKeyIn(value, isMac()), isMac())}
        </Action>
      </div>
    </Row>
  )
}
