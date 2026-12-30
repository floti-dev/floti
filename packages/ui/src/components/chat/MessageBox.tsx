import { useEffect, useId, useLayoutEffect, useRef, useState, type JSX, type KeyboardEvent, type RefObject } from 'react'
import { commandTyped, matching, MOST_PICTURES, type Command, type OutboxView, type StopStanding } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { IconButton } from '../IconButton'
import { AheadIcon, DocIcon, PictureIcon, SlashIcon, StopIcon } from '../icons'
import { rowFill } from '../ListRow'
import { TalkMic, TalkWave } from '../speech/Talk'
import type { TalkView } from '../speech/types'
import { UseOther } from '../speech/UseOther'
import { useChatWorld } from './context'
import { Attached } from './Pictures'
import { Underlined } from './Underlined'

export interface MessageBoxProps extends Pick<OutboxView, 'draft' | 'pictures' | 'trouble' | 'back' | 'improved'> {
  /** The session it writes to, by its name. */
  to: string
  commands: readonly Command[]
  takesPictures: boolean
  live: boolean
  stop: StopStanding | null
  /** Send is the main button once there is something to send. */
  main: boolean
  talk?: TalkView | undefined
  boxRef: RefObject<HTMLTextAreaElement | null>
}

/** Where the user writes to the session. */
export function MessageBox({ to, draft, pictures, trouble, back, improved, commands, takesPictures, live, stop, main, talk, boxRef: box }: MessageBoxProps): JSX.Element {
  const { actions } = useChatWorld()
  const listId = useId()
  const chooser = useRef<HTMLInputElement>(null)
  const typed = commandTyped(draft)
  /** The draft whose list the user put away. */
  const [closed, setClosed] = useState<string | null>(null)
  const found = typed === null || closed === draft ? [] : matching(commands, typed)
  const [picked, setPicked] = useState({ of: '', at: 0 })
  const at = picked.of === draft ? Math.min(picked.at, found.length - 1) : 0
  // What is being said is part of the message.
  const canSend = live && (talk === undefined || talk.doing === 'rest') && (draft.trim() !== '' || pictures.length > 0)

  useLayoutEffect(() => {
    const text = box.current
    // The keyboard stays where the user went meanwhile.
    if (back === null || text === null || text.ownerDocument.activeElement !== text) return
    text.setSelectionRange(back.caret, back.caret)
  }, [box, back])

  const focus = (): void => box.current?.focus()
  const choose = ({ name }: Command): void => {
    actions.onWrite(`/${name} `)
    focus()
  }
  const send = (): void => {
    if (canSend) actions.onSend()
  }
  const onKeyDown = (event: KeyboardEvent): void => {
    // Enter ends a word that is being composed.
    if (event.nativeEvent.isComposing || event.ctrlKey || event.altKey || event.metaKey) return
    const command = found[at]
    if (command !== undefined && !event.shiftKey) {
      const step = { ArrowDown: 1, ArrowUp: -1 }[event.key]
      if (step !== undefined) {
        event.preventDefault()
        return setPicked({ of: draft, at: (at + step + found.length) % found.length })
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        event.stopPropagation()
        return setClosed(draft)
      }
      if (event.key === 'Tab' || (event.key === 'Enter' && command.name !== typed)) {
        event.preventDefault()
        return choose(command)
      }
    }
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      send()
    }
  }

  return (
    <div className="relative flex flex-col gap-2">
      {found.length > 0 && <Commands id={listId} commands={found} at={at} onChoose={choose} />}
      {trouble !== null && (
        <p role="alert" className="px-1.5 text-secondary text-danger">
          {trouble}
        </p>
      )}
      {pictures.length > 0 && (
        <div className="flex gap-2 overflow-x-auto">
          {pictures.map((picture, index) => (
            <Attached key={picture.key} picture={picture} index={index} of={pictures.length} onRemove={() => actions.onRemovePicture(picture.key)} />
          ))}
        </div>
      )}
      {improved !== null && <UseOther shows={improved.shows} onSwap={actions.onSwap} className="self-start" />}
      <div className="field flex items-end rounded-sheet p-2" onMouseDown={(event) => event.target === event.currentTarget && (event.preventDefault(), focus())}>
        <IconButton
          label="Commands and skills"
          disabled={!live || draft !== ''}
          onClick={() => {
            actions.onWrite('/')
            focus()
          }}
        >
          <SlashIcon width={20} height={20} />
        </IconButton>
        {takesPictures && (
          <>
            <IconButton label="Add pictures" disabled={pictures.length >= MOST_PICTURES} onClick={() => chooser.current?.click()}>
              <PictureIcon width={20} height={20} />
            </IconButton>
            <input
              ref={chooser}
              type="file"
              accept="image/*"
              multiple
              hidden
              aria-label="Pictures"
              onChange={({ currentTarget }) => {
                actions.onAddPictures([...(currentTarget.files ?? [])])
                // The same one can be chosen again.
                currentTarget.value = ''
                focus()
              }}
            />
          </>
        )}
        {actions.onAddFile !== undefined && (
          <IconButton label="Add a file" onClick={actions.onAddFile}>
            <DocIcon width={20} height={20} />
          </IconButton>
        )}
        <div className="relative flex min-w-0 flex-1">
          <textarea
            ref={box}
            rows={1}
            value={draft}
            placeholder={`Message ${to}`}
            aria-label={`Message ${to}`}
            aria-autocomplete="list"
            aria-controls={found.length > 0 ? listId : undefined}
            aria-activedescendant={found.length > 0 ? `${listId}-${String(at)}` : undefined}
            onChange={({ target }) => actions.onWrite(target.value)}
            onKeyDown={onKeyDown}
            onPaste={(event) => {
              const files = [...event.clipboardData.files]
              if (!takesPictures || files.length === 0) return
              event.preventDefault()
              actions.onAddPictures(files)
            }}
            className="field-bare field-sizing-content max-h-[180px] min-h-8 flex-1 resize-none px-2 py-[5px] text-chat outline-none select-text"
          />
          {improved !== null && <Underlined boxRef={box} text={draft} marks={improved.marks} />}
        </div>
        {talk !== undefined && <TalkWave talk={talk} size="md" />}
        {stop !== null && (
          // Beside Send, whose place never changes.
          <IconButton label="Stop" disabled={stop === 'held'} className="mr-1 text-danger hover:text-danger" onClick={actions.onStop}>
            <StopIcon width={16} height={16} />
          </IconButton>
        )}
        {talk !== undefined && (
          <span className="mr-1 grid">
            <TalkMic talk={talk} size="md" />
          </span>
        )}
        <button
          type="button"
          aria-label="Send"
          title="Send"
          disabled={!canSend}
          onClick={send}
          className={cn(
            'grid size-8 shrink-0 place-items-center rounded-well transition-colors disabled:text-off',
            canSend && (main ? 'bg-main text-on-main hover:bg-main-pressed' : 'bg-fill text-fg hover:bg-fill-strong active:bg-fill-pressed')
          )}
        >
          <AheadIcon width={18} height={18} />
        </button>
      </div>
    </div>
  )
}

function Commands({ id, commands, at, onChoose }: { id: string; commands: readonly Command[]; at: number; onChoose: (command: Command) => void }): JSX.Element {
  const list = useRef<HTMLUListElement>(null)
  useEffect(() => {
    // Chromium answers a promise, which an effect must not return.
    void list.current?.children[at]?.scrollIntoView({ block: 'nearest' })
  }, [at])
  return (
    <ul
      ref={list}
      id={id}
      role="listbox"
      aria-label="Commands and skills"
      className="popup absolute inset-x-0 bottom-full z-10 m-0 mb-2 max-h-[264px] list-none overflow-y-auto p-1.5"
    >
      {commands.map((command, index) => (
        <li
          key={command.name}
          id={`${id}-${String(index)}`}
          role="option"
          aria-selected={index === at}
          // The text keeps the keyboard.
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => onChoose(command)}
          className={cn('flex min-h-8 cursor-pointer items-baseline gap-3 rounded-raised px-2.5 py-1.5', rowFill(), index === at && 'bg-fill')}
        >
          <span className="shrink-0 font-mono text-code">/{command.name}</span>
          {command.description !== null && <span className="min-w-0 truncate text-secondary text-fg-muted">{command.description}</span>}
        </li>
      ))}
    </ul>
  )
}
