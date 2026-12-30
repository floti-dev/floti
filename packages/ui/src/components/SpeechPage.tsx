import { useState, type FormEvent, type JSX, type ReactNode } from 'react'
import { downloadedOf, downloadSize } from '@floti/core/speech'
import { SPEECH_WORDS, type SpeechWord } from '@floti/core/types'
import { cn } from '../lib/cn'
import { Button } from './Button'
import { TextInput } from './Field'
import { IconButton } from './IconButton'
import { CloseIcon } from './icons'
import { PanelKeySetting, type PanelKeySettingProps } from './PanelKeySetting'
import { Divider, Group, Row, Select, SettingsPage } from './SettingsKit'
import { Switch } from './Switch'

/** How speech to text stands on this PC, as its host says it. */
export interface SpeechStands {
  readonly standing: { readonly kind: 'unavailable' | 'off' | 'downloading' | 'ready' } | { readonly kind: 'failed'; readonly why: string }
  /** How large all it needs is, and how much of that is here. */
  readonly bytes: number
  readonly here: number
}

export interface SpeechPageProps {
  /** Null while that is not known. */
  speech: SpeechStands | null
  /** Why the last change was refused. */
  problem: string | null
  onTurnOn: () => void
  /** Turns it off, and with `remove` deletes what was downloaded. */
  onTurnOff: (remove: boolean) => void
  speechKey: Omit<PanelKeySettingProps, 'setting'>
  /** The chosen microphone by its name, or null for the system's own. */
  microphone: string | null
  /** The names of the ones there are. */
  microphones: readonly string[]
  onMicrophone: (name: string | null) => void
  words: readonly SpeechWord[]
  onWords: (words: SpeechWord[]) => void
}

/** Settings > Speech: talking in place of typing, on this PC. */
export function SpeechPage({ speech, problem, onTurnOn, onTurnOff, speechKey, microphone, microphones, onMicrophone, words, onWords }: SpeechPageProps): JSX.Element {
  const kind = speech?.standing.kind ?? 'unavailable'
  if (speech === null || speech.standing.kind === 'unavailable') {
    return (
      <SettingsPage data-settings-section="speech" title="Speech" sole={false}>
        <p className="mt-6 text-secondary text-fg-muted">Speech to text does not run on this PC.</p>
      </SettingsPage>
    )
  }
  const { standing, bytes, here } = speech
  const trouble = problem ?? (standing.kind === 'failed' ? standing.why : null)
  const isReady = kind === 'ready'
  const isGone = microphone !== null && !microphones.includes(microphone)
  return (
    <SettingsPage data-settings-section="speech" title="Speech" sole={false}>
      <Group name="speech" title="Speech" untitled>
        <Row label="Speech to text">
          <span className="flex items-center gap-3">
            {kind === 'off' && here < bytes && <Size>{downloadSize(bytes)}</Size>}
            {kind === 'downloading' && (
              <>
                <span aria-hidden className="flex h-0.5 w-[120px] overflow-hidden rounded-full bg-fill-strong">
                  <i className="rounded-full bg-fg" style={{ width: `${String(bytes === 0 ? 0 : (100 * here) / bytes)}%` }} />
                </span>
                <Size>{downloadedOf(here, bytes)}</Size>
              </>
            )}
            <Switch label="Speech to text" on={kind !== 'off'} onChange={(on) => (on ? onTurnOn() : onTurnOff(false))} />
          </span>
        </Row>
        {trouble !== null && (
          <div role="alert" className="flex items-center gap-3">
            <p className="min-w-0 flex-1 text-secondary break-words text-danger">{trouble}</p>
            {standing.kind === 'failed' && <Button onClick={onTurnOn}>Try again</Button>}
          </div>
        )}
        {isReady && (
          <>
            <Divider />
            <PanelKeySetting setting="speechKey" {...speechKey} />
            <Divider />
            <Row label="Microphone">
              <Select value={microphone ?? ''} label="Microphone" onChange={(name) => onMicrophone(name === '' ? null : name)}>
                <option value="">System default</option>
                {microphones.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
                {isGone && <option value={microphone}>{microphone}, not connected</option>}
              </Select>
            </Row>
          </>
        )}
      </Group>
      {isReady && <OwnWords words={words} onWords={onWords} />}
      {here > 0 && kind !== 'downloading' && (
        <Group name="speech-downloaded" title="Downloaded">
          <Row label="Speech to text">
            <span className="flex items-center gap-2">
              <Size>{downloadSize(here)}</Size>
              <Button kind="quiet-danger" size="sm" className="-mr-2" onClick={() => onTurnOff(true)}>
                Remove
              </Button>
            </span>
          </Row>
        </Group>
      )}
    </SettingsPage>
  )
}

const Size = ({ children }: { children: ReactNode }): JSX.Element => <span className="text-secondary text-fg-muted tabular-nums">{children}</span>

const COLUMNS = 'grid grid-cols-[repeat(3,minmax(0,1fr))_52px] items-center gap-x-2 @[560px]:grid-cols-[150px_190px_minmax(0,1fr)_52px]'

const EMPTY = { word: '', heard: '', what: '' }

/** `floaty, flow tea` as the two it is. */
const heardIn = (text: string): string[] => [...new Set(text.split(',').map((each) => each.trim()))].filter((each) => each !== '').slice(0, SPEECH_WORDS.heard)

/** Words written the user's way. Added again, one takes the place of the last. */
function OwnWords({ words, onWords }: Pick<SpeechPageProps, 'words' | 'onWords'>): JSX.Element {
  const [adding, setAdding] = useState(EMPTY)
  const word = adding.word.trim()
  const others = words.filter((each) => each.word !== word)
  const canAdd = word !== '' && others.length < SPEECH_WORDS.most
  const add = (event: FormEvent): void => {
    event.preventDefault()
    if (!canAdd) return
    onWords([...others, { word, heard: heardIn(adding.heard), what: adding.what.trim() || null }])
    setAdding(EMPTY)
  }
  const field = (name: keyof typeof EMPTY, label: string, className?: string): JSX.Element => (
    <TextInput
      aria-label={label}
      value={adding[name]}
      maxLength={SPEECH_WORDS.letters}
      className={className}
      onChange={({ target }) => setAdding((now) => ({ ...now, [name]: target.value }))}
    />
  )
  return (
    <Group name="speech-words" title="Own words">
      <div className="@container">
        <div aria-hidden className={cn(COLUMNS, 'h-7 text-label text-fg-subtle')}>
          <span>Word</span>
          <span>Heard as</span>
          <span>What it is</span>
        </div>
        <ul aria-label="Own words" className="m-0 list-none p-0">
          {words.map(({ word: name, heard, what }) => (
            <li key={name} className={cn(COLUMNS, 'min-h-8 text-body')}>
              <span title={name} className="truncate text-fg">
                {name}
              </span>
              <span title={heard.join(', ')} className="truncate text-fg-muted">
                {heard.join(', ')}
              </span>
              <span title={what ?? undefined} className="truncate text-fg-muted">
                {what}
              </span>
              <IconButton size="sm" label={`Remove ${name}`} className="justify-self-end" onClick={() => onWords(words.filter((each) => each.word !== name))}>
                <CloseIcon width={12} height={12} />
              </IconButton>
            </li>
          ))}
        </ul>
        <form className={cn(COLUMNS, 'pt-2')} onSubmit={add}>
          {field('word', 'Word', '-ml-2.5 w-[calc(100%+10px)]')}
          {field('heard', 'Heard as')}
          {field('what', 'What it is')}
          <Button type="submit" disabled={!canAdd} className="justify-self-end">
            Add
          </Button>
        </form>
      </div>
    </Group>
  )
}
