import { useEffect, useState, useSyncExternalStore } from 'react'
import type { AppSettings } from '@floti/core/types'
import { keysBeside, type SpeechPageProps, type SpeechPartOf } from '@floti/ui'
import { desktop, hostSpeech } from '../bridge'
import { microphoneNames } from './microphone'

export interface SpeechSettings {
  settings: Pick<AppSettings, 'speechKey' | 'panelKey' | 'nextSessionKey' | 'previousSessionKey' | 'speechMicrophone' | 'speechWords'>
  onChange: (patch: Partial<AppSettings>) => void
  /** Whether the page or a search shows it: the microphones are looked for only then. */
  shown: boolean
}

/** What Settings > Speech dictation shows, always of this PC's host: the sound goes there, wherever a session runs. */
export function useSpeechSettings({ settings, onChange, shown }: SpeechSettings): SpeechPageProps {
  const state = useSyncExternalStore(hostSpeech.state.subscribe, hostSpeech.state.get)
  const [problem, setProblem] = useState<SpeechPageProps['problem']>(null)
  const microphones = useMicrophones(shown)
  const ask = (part: SpeechPartOf, asked: Promise<void>): void => {
    setProblem(null)
    asked.catch((error: unknown) => setProblem({ part, why: error instanceof Error ? error.message : String(error) }))
  }
  return {
    speech: state?.speech ?? null,
    improved: state?.cleanup ?? null,
    problem,
    onTurnOn: (part) => ask(part, hostSpeech.turnOn(part)),
    onTurnOff: (part, remove) => ask(part, hostSpeech.turnOff(part, remove)),
    speechKey: {
      value: settings.speechKey,
      taken: keysBeside('speechKey', settings),
      onChange: (speechKey) => onChange({ speechKey }),
      record: (onHeard) => {
        const off = desktop.on('panelKeys:heard', onHeard)
        return desktop.invoke('panelKeys:record', { kind: 'speech' }).finally(off)
      },
      onGiveUp: () => desktop.send('panelKeys:leave')
    },
    microphone: settings.speechMicrophone,
    microphones,
    onMicrophone: (speechMicrophone) => onChange({ speechMicrophone }),
    words: settings.speechWords,
    onWords: (speechWords) => onChange({ speechWords })
  }
}

/** The microphones there are, as they come and go. */
function useMicrophones(shown: boolean): readonly string[] {
  const [names, setNames] = useState<readonly string[]>([])
  useEffect(() => {
    if (!shown) return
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
  }, [shown])
  return names
}
