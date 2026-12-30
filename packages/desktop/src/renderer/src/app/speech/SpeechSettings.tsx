import { useEffect, useState, useSyncExternalStore, type JSX } from 'react'
import type { AppSettings } from '@floti/core/types'
import { keysBeside, SpeechPage } from '@floti/ui'
import { desktop, hostSpeech } from '../bridge'
import { microphoneNames } from './microphone'

export interface SpeechSettingsProps {
  settings: Pick<AppSettings, 'speechKey' | 'panelKey' | 'nextSessionKey' | 'previousSessionKey' | 'speechMicrophone' | 'speechWords'>
  onChange: (patch: Partial<AppSettings>) => void
}

/** Settings > Speech, always of this PC's host: the sound goes there, wherever a session runs. */
export function SpeechSettings({ settings, onChange }: SpeechSettingsProps): JSX.Element {
  const state = useSyncExternalStore(hostSpeech.state.subscribe, hostSpeech.state.get)
  const [problem, setProblem] = useState<string | null>(null)
  const ask = (asked: Promise<void>): void => {
    setProblem(null)
    asked.catch((error: unknown) => setProblem(error instanceof Error ? error.message : String(error)))
  }
  return (
    <SpeechPage
      speech={state?.speech ?? null}
      problem={problem}
      onTurnOn={() => ask(hostSpeech.turnOn())}
      onTurnOff={(remove) => ask(hostSpeech.turnOff(remove))}
      speechKey={{
        value: settings.speechKey,
        taken: keysBeside('speechKey', settings),
        onChange: (speechKey) => onChange({ speechKey }),
        record: (onHeard) => {
          const off = desktop.on('panelKeys:heard', onHeard)
          return desktop.invoke('panelKeys:record', { kind: 'speech' }).finally(off)
        },
        onGiveUp: () => desktop.send('panelKeys:leave')
      }}
      microphone={settings.speechMicrophone}
      microphones={useMicrophones()}
      onMicrophone={(speechMicrophone) => onChange({ speechMicrophone })}
      words={settings.speechWords}
      onWords={(speechWords) => onChange({ speechWords })}
    />
  )
}

/** The microphones there are, as they come and go. */
function useMicrophones(): readonly string[] {
  const [names, setNames] = useState<readonly string[]>([])
  useEffect(() => {
    let isLeft = false
    const { mediaDevices } = navigator
    const read = (): void => {
      void microphoneNames().then(
        (found) => !isLeft && setNames(found),
        () => undefined
      )
    }
    read()
    mediaDevices.addEventListener('devicechange', read)
    return () => {
      isLeft = true
      mediaDevices.removeEventListener('devicechange', read)
    }
  }, [])
  return names
}
