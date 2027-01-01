import { useState, type FormEvent, type JSX } from 'react'
import { downloadedOf, downloadSize } from '@floti/core/speech'
import { settingEntry, SPEECH_WORDS, type SpeechWord } from '@floti/core/types'
import { cn } from '../lib/cn'
import { Button } from './Button'
import { TextInput } from './Field'
import { IconButton } from './IconButton'
import { CloseIcon } from './icons'
import { PanelKeySetting, type PanelKeySettingProps } from './PanelKeySetting'
import { labelOf, type SettingRow } from './settings/rows'
import { Group, Row, RowPlace, Select, SettingsPage } from './SettingsKit'
import { TurnOffDialog, TurnOnDialog } from './speech/PartDialogs'
import { Switch } from './Switch'

/** How Speech dictation stands on this PC, as its host says it. */
export interface SpeechStands {
  readonly standing: { readonly kind: 'unavailable' | 'off' | 'downloading' | 'ready' } | { readonly kind: 'failed'; readonly why: string }
  /** How large all it needs is, and how much of that is here. */
  readonly bytes: number
  readonly here: number
  /** Something to know about it, as a sentence. */
  readonly note?: string | null | undefined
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

const isOn = (part: SpeechStands | null): boolean => part !== null && part.standing.kind !== 'off' && part.standing.kind !== 'unavailable'

type SpeechRow = Omit<SettingRow, 'draw' | 'shown'> & { draw?: (props: SpeechPageProps) => JSX.Element | null }

const isReady = ({ speech }: SpeechPageProps): boolean => speech?.standing.kind === 'ready'

const ROWS: readonly SpeechRow[] = [
  {
    id: 'speech',
    keys: ['speech'],
    page: 'speech',
    group: 'Speech dictation',
    label: labelOf('speech'),
    names: ['voice typing', 'talk'],
    draw: (page) => (page.speech === null || page.speech.standing.kind === 'unavailable' ? null : <DictationRow {...page} speech={page.speech} />)
  },
  {
    id: 'speechKey',
    keys: ['speechKey'],
    page: 'speech',
    group: 'Speech dictation',
    label: labelOf('speechKey'),
    names: ['dictation key', 'shortcut', 'hotkey'],
    draw: (page) => (isReady(page) ? <PanelKeySetting setting="speechKey" {...page.speechKey} /> : null)
  },
  {
    id: 'speechMicrophone',
    keys: ['speechMicrophone'],
    page: 'speech',
    group: 'Speech dictation',
    label: labelOf('speechMicrophone'),
    names: ['input device'],
    draw: (page) => (isReady(page) ? <MicrophoneRow {...page} /> : null)
  },
  { id: 'speechWords', keys: ['speechWords'], page: 'speech', group: 'Custom words', label: labelOf('speechWords'), names: ['vocabulary', 'dictionary'] }
]

/** The page's settings, as the search finds them: those this PC's Speech dictation has now. */
export const SPEECH_ROWS: readonly SettingRow[] = ROWS.map(({ draw, ...row }) => ({
  ...row,
  isThisPcs: true,
  shown: ({ speech }) => speech !== undefined && (draw !== undefined || isReady(speech)),
  ...(draw !== undefined && { draw: ({ speech }) => (speech === undefined ? null : draw(speech)) })
}))

/** Settings > Speech dictation: talking in place of typing, on this PC. */
export function SpeechPage(props: SpeechPageProps): JSX.Element {
  const { speech, words, onWords } = props
  if (speech === null || speech.standing.kind === 'unavailable') {
    return (
      <SettingsPage section="speech">
        <p className="text-secondary text-fg-muted">{speech?.note ?? 'Speech dictation does not run on this PC.'}</p>
      </SettingsPage>
    )
  }
  return (
    <SettingsPage section="speech">
      <Group name="speech" title="Speech dictation" untitled>
        {ROWS.map(({ id, draw }) => {
          const drawn = draw?.(props) ?? null
          return drawn && (
            <RowPlace key={id} id={id}>
              {drawn}
            </RowPlace>
          )
        })}
      </Group>
      {isReady(props) && (
        <Group name="speech-words" title="Custom words">
          <RowPlace id="speechWords">
            <CustomWords words={words} onWords={onWords} />
          </RowPlace>
        </Group>
      )}
    </SettingsPage>
  )
}

function MicrophoneRow({ microphone, microphones, onMicrophone }: Pick<SpeechPageProps, 'microphone' | 'microphones' | 'onMicrophone'>): JSX.Element {
  return (
    <Row label="Microphone">
      <Select value={microphone ?? ''} label="Microphone" onChange={(name) => onMicrophone(name === '' ? null : name)}>
        <option value="">System default</option>
        {microphones.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
        {microphone !== null && !microphones.includes(microphone) && <option value={microphone}>{microphone}, not connected</option>}
      </Select>
    </Row>
  )
}

/** The switch, and under it how large it is or how far its download, and what went wrong. */
function DictationRow({ speech, problem, onTurnOn, onTurnOff }: { speech: SpeechStands } & Pick<SpeechPageProps, 'problem' | 'onTurnOn' | 'onTurnOff'>): JSX.Element {
  const [asks, setAsks] = useState<'on' | 'off' | null>(null)
  const { standing, bytes, here, note } = speech
  const label = settingEntry('speech').label
  const on = isOn(speech)
  const trouble = problem ?? (standing.kind === 'failed' ? standing.why : null)
  // Ready without all of them it has older ones, whose size is not known.
  const isOnOlder = standing.kind === 'ready' && here < bytes
  // Newer files may come while it is ready with those it has, and may fail to.
  const comes = standing.kind === 'downloading' || (isOnOlder && note == null)
  const change = (next: boolean): void => {
    if (next ? here < bytes : here > 0 || isOnOlder) setAsks(next ? 'on' : 'off')
    else if (next) onTurnOn()
    else onTurnOff(false)
  }
  const close = (): void => setAsks(null)
  return (
    <>
      <Row
        label={label}
        hint={
          <>
            {comes ? (
              <span className="flex items-center gap-2.5 tabular-nums">
                <span aria-hidden className="flex h-0.5 w-[120px] overflow-hidden rounded-full bg-fill-strong">
                  <i className="rounded-full bg-fg" style={{ width: `${String(bytes === 0 ? 0 : (100 * here) / bytes)}%` }} />
                </span>
                {downloadedOf(here, bytes)}
              </span>
            ) : (
              bytes > 0 && <span className="tabular-nums">{downloadSize(bytes)}</span>
            )}
            {note != null && <span className="block break-words">{note}</span>}
            {trouble !== null && (
              <span role="alert" className="block break-words text-danger">
                {trouble}
              </span>
            )}
          </>
        }
      >
        <span className="flex items-center gap-3">
          {(standing.kind === 'failed' || (on && note != null)) && <Button onClick={onTurnOn}>Try again</Button>}
          <Switch label={label} on={on} onChange={change} />
        </span>
      </Row>
      {/* It may have been turned on or off elsewhere meanwhile. */}
      {asks === 'on' && !on && (
        <TurnOnDialog
          name={label}
          bytes={bytes - here}
          onCancel={close}
          onDownload={() => {
            close()
            onTurnOn()
          }}
        />
      )}
      {asks === 'off' && on && (
        <TurnOffDialog
          name={label}
          bytes={isOnOlder ? null : here}
          onClose={close}
          onTurnOff={(remove) => {
            close()
            onTurnOff(remove)
          }}
        />
      )}
    </>
  )
}

const COLUMNS = 'grid grid-cols-[repeat(2,minmax(0,1fr))_52px] items-center gap-x-2 @[560px]:grid-cols-[150px_minmax(0,1fr)_52px]'

const EMPTY = { word: '', heard: '' }

/** `floaty, flow tea` as the two it is. */
const heardIn = (text: string): string[] => [...new Set(text.split(',').map((each) => each.trim()))].filter((each) => each !== '').slice(0, SPEECH_WORDS.heard)

/** Words written the user's way. Added again, one takes the place of the last. A meaning one has is kept, and not shown. */
function CustomWords({ words, onWords }: Pick<SpeechPageProps, 'words' | 'onWords'>): JSX.Element {
  const [adding, setAdding] = useState(EMPTY)
  const word = adding.word.trim()
  const others = words.filter((each) => each.word !== word)
  const canAdd = word !== '' && others.length < SPEECH_WORDS.most
  const add = (event: FormEvent): void => {
    event.preventDefault()
    if (!canAdd) return
    const known = words.find((each) => each.word === word)?.what ?? null
    onWords([...others, { word, heard: heardIn(adding.heard), what: known }])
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
    <div className="@container">
      <div aria-hidden className={cn(COLUMNS, 'h-7 text-label text-fg-subtle')}>
        <span>Word</span>
        <span>Sounds like</span>
      </div>
      <ul aria-label="Custom words" className="m-0 list-none p-0">
        {words.map(({ word: name, heard }) => (
          <li key={name} className={cn(COLUMNS, 'min-h-8 text-body')}>
            <span title={name} className="truncate text-fg">
              {name}
            </span>
            <span title={heard.join(', ')} className="truncate text-fg-muted">
              {heard.join(', ')}
            </span>
            <IconButton size="sm" label={`Remove ${name}`} className="justify-self-end" onClick={() => onWords(words.filter((each) => each.word !== name))}>
              <CloseIcon width={12} height={12} />
            </IconButton>
          </li>
        ))}
      </ul>
      <form className={cn(COLUMNS, 'pt-2')} onSubmit={add}>
        {field('word', 'Word', '-ml-2.5 w-[calc(100%+10px)]')}
        {field('heard', 'Sounds like')}
        <Button type="submit" disabled={!canAdd} className="justify-self-end">
          Add
        </Button>
      </form>
    </div>
  )
}
