import { useLayoutEffect, useRef, useState, type JSX, type ReactNode } from 'react'
import { headingOf, pathOf, totalOf, within, type PromptState } from '@floti/core/chat'
import type { SessionPrompt } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { useOwnWindow } from '../../lib/ownWindow'
import { Button } from '../Button'
import { BehindIcon, TerminalIcon } from '../icons'
import { StateMark } from '../StateMark'
import { useChatWorld } from './context'
import { Counts, Diff, Files } from './Diff'

const CARD = 'rounded-sheet bg-fill-faint px-3 py-2.5'

interface RequestProps {
  prompt: SessionPrompt
  state: PromptState
  live: boolean
  /** Its first answer is the main button. */
  main: boolean
}

/** What the agent asks to do, and its answers. */
export function Request({ prompt, state: { standing, reason }, live, main }: RequestProps): JSX.Element {
  const { agent, actions } = useChatWorld()
  const inTerminal = prompt.answers.length === 0
  const rests = !live || standing === 'asked'
  const kind = main ? 'main' : 'plain'
  return (
    <section data-chat-request={prompt.id} aria-label="Request" className={cn(CARD, 'flex flex-col gap-1.5')}>
      <p role="status" className="flex items-center gap-2.5 text-strong">
        <StateMark state="waiting" />
        {headingOf(prompt, agent.name)}
      </p>
      <div className="flex flex-col gap-1.5 pl-[22px]">
        <Asked prompt={prompt} />
        {prompt.description !== undefined && prompt.description !== '' && <p className="line-clamp-4 text-secondary text-fg-muted">{prompt.description}</p>}
        {inTerminal && <p className="text-secondary text-fg-muted">Answer this one in the terminal.</p>}
        {reason !== null && (
          <p role="alert" className={cn('text-secondary', standing === 'refused' ? 'text-danger' : 'text-warn')}>
            {reason}
          </p>
        )}
      </div>
      <div className="flex justify-end gap-1">
        {inTerminal || standing === 'refused' ? (
          <Button size="sm" kind={kind} icon={<TerminalIcon width={14} height={14} />} onClick={actions.onTerminal}>
            Open terminal
          </Button>
        ) : (
          <>
            {prompt.answers.includes('allowOnce') && (
              <Button size="sm" kind={kind} disabled={rests} onClick={() => actions.onAnswer(prompt, 'allowOnce')}>
                Allow once
              </Button>
            )}
            {prompt.answers.includes('deny') && (
              <Button size="sm" kind="quiet" className="px-2.5 font-medium text-fg" disabled={rests} onClick={() => actions.onAnswer(prompt, 'deny')}>
                Deny
              </Button>
            )}
          </>
        )}
      </div>
    </section>
  )
}

/** The command, the change or the question itself. */
function Asked({ prompt: { id, action, text, edits = [], answers } }: { prompt: SessionPrompt }): JSX.Element | null {
  const { folder } = useChatWorld()
  if (action === 'edit') {
    const [only] = edits
    const one = edits.length === 1 && only !== undefined ? only : null
    return (
      <>
        <p className="flex items-center gap-2.5">
          <span className={cn('min-w-0 break-all select-text', edits.length < 2 && 'font-mono text-code')}>
            {one !== null ? pathOf(one, folder) : edits.length > 1 ? `${String(edits.length)} files` : within(text, folder)}
          </span>
          {edits.length > 0 && <Counts {...totalOf(edits)} />}
        </p>
        {edits.length > 0 && (
          <Well className="max-h-[min(26vh,240px)] rounded-field bg-fill-faint">{one !== null ? <Diff id={id} edit={one} /> : <Files id={id} edits={edits} />}</Well>
        )}
      </>
    )
  }
  if (text === '') return null
  if (action === 'other' && answers.length === 0) return <p className="line-clamp-6 text-secondary">{text}</p>
  return (
    <Well className="max-h-[120px]">
      <pre className="m-0 font-mono text-code break-words whitespace-pre-wrap select-text">{text}</pre>
    </Well>
  )
}

/** What is allowed or denied. While its end is out of sight it says so, so that nobody allows the start alone. */
function Well({ className, children }: { className: string; children: ReactNode }): JSX.Element {
  const view = useOwnWindow()
  const ref = useRef<HTMLDivElement>(null)
  const [more, setMore] = useState(false)
  const look = (): void => {
    const well = ref.current
    if (well !== null) setMore(well.scrollHeight - well.clientHeight - well.scrollTop > 9)
  }
  useLayoutEffect(() => {
    const well = ref.current
    if (well === null || typeof view.ResizeObserver === 'undefined') return
    const observer = new view.ResizeObserver(look)
    for (const element of [well, ...well.children]) observer.observe(element)
    return () => observer.disconnect()
  }, [view])
  return (
    <div className="relative">
      <div ref={ref} role="group" aria-label="What it asks to do" tabIndex={more ? 0 : undefined} onScroll={look} className={cn('overflow-y-auto', className)}>
        <div>{children}</div>
      </div>
      {more && (
        <span role="img" aria-label="More below" className="pointer-events-none absolute right-2 bottom-1.5 grid size-6 place-items-center rounded-full bg-surface-raised text-fg">
          <BehindIcon width={14} height={14} />
        </span>
      )}
    </div>
  )
}

/** The agent waits for an answer that is given in its terminal. */
export function Asks({ says, main }: { says: string; main: boolean }): JSX.Element {
  const { actions } = useChatWorld()
  return (
    <div role="status" className={cn(CARD, 'flex items-center gap-2.5')}>
      <StateMark state="waiting" />
      <span className="line-clamp-3 min-w-0 flex-1 text-secondary">{says}</span>
      <Button size="sm" kind={main ? 'main' : 'plain'} icon={<TerminalIcon width={14} height={14} />} onClick={actions.onTerminal}>
        Open terminal
      </Button>
    </div>
  )
}
