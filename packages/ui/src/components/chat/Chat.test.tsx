import { fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { Cell, pageFinder, type SessionPrompt } from '@floti/core/chat'
import { Chat } from './Chat'
import { actions, answered, attachment, chatProps, EMPTY, outgoing, said, talk, tool, Written } from './chat.testkit'
import type { ChatProps } from './types'

const PROMPT: SessionPrompt = { id: 'p1', tool: 'Bash', action: 'run', text: 'pnpm test:touch', answers: ['allowOnce', 'deny'] }

function show(more: Partial<ChatProps> = {}) {
  const calls = actions()
  const props = chatProps({ actions: calls, ...more })
  return { calls, props, ...render(<Written {...props} />) }
}
const box = () => screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Message Clip editor' })
const press = (name: string | RegExp) => userEvent.click(screen.getByRole('button', { name }))

it('draws what was said, who answered, and what the agent did on lines that open', async () => {
  show({
    conversation: talk([
      said('u1', 'Let me drag either end.'),
      answered('a1', 'I’ll keep the **original** file.'),
      {
        kind: 'tools',
        key: 't1',
        tools: [tool('t1', 'Read', '/work/cove/a.ts', { output: { text: 'const a = 1', truncated: false } }), tool('t2', 'Read', '/work/cove/b.ts', { state: 'failed' })]
      }
    ])
  })
  screen.getByText('Let me drag either end.')
  screen.getByText('Claude Code')
  expect(screen.getByText('original').className).toContain('font-medium')
  expect(screen.queryByText('a.ts')).toBeNull()
  await press('Read 2 files, Read, 1 failed')
  await press('Read, a.ts')
  screen.getByText('const a = 1')
  expect(screen.getByRole('button', { name: 'Read, a.ts' }).getAttribute('aria-expanded')).toBe('true')
})

it('opens an edit onto its diff, each line with its number and sign', async () => {
  const edits = [
    {
      path: '/work/cove/src/trim.ts',
      change: 'changed' as const,
      added: 1,
      removed: 1,
      truncated: true,
      hunks: [{ oldStart: 4, newStart: 4, lines: [' const start = 0', '-const end = 1', '+const end = 16'] }]
    }
  ]
  show({ conversation: talk([{ kind: 'edit', key: 'e1', tool: { ...tool('e1', 'Edit', 'trim.ts'), edits } }]) })
  await press(/^Edited, trim\.ts/)
  screen.getByText('src/trim.ts')
  const added = screen.getByText('const end = 16').parentElement
  expect(added?.textContent).toBe('5+const end = 16')
  expect(added?.className).toContain('bg-diff-added')
  screen.getByText('Diff cut. The whole change is on the computer.')
})

it('counts an edit’s lines without the side that has none', () => {
  const edit = { path: 'a.ts', change: 'changed' as const, added: 2, removed: 0, truncated: false, hunks: [] }
  show({ conversation: talk([{ kind: 'edit', key: 'e', tool: { ...tool('e', 'Edit', ''), edits: [edit] } }]) })
  expect(screen.getByRole('img', { name: '2 lines added, 0 lines removed' }).textContent).toBe('+2')
})

it('opens a file by its name in a line, at the first change where there is one, and leaves the line as it is', async () => {
  const file = (path: string, more: object = {}) => ({ path, change: 'changed' as const, added: 1, removed: 0, truncated: false, hunks: [], ...more })
  const { calls } = show({
    conversation: talk([
      { kind: 'tools', key: 'r', tools: [tool('r', 'Read', '/work/cove/src/cut.ts')] },
      { kind: 'tools', key: 'g', tools: [tool('g', 'Grep', 'src/cut.ts')] },
      { kind: 'edit', key: 'e', tool: { ...tool('e', 'Edit', ''), edits: [file('/work/cove/a.ts', { hunks: [{ newStart: 4, lines: [' x', '+y'] }] }), file('b.ts', { change: 'moved', movedTo: 'c.ts' })] } }
    ])
  })
  await press('Open src/cut.ts')
  await press('Open a.ts')
  await press('Open c.ts')
  expect(calls.onOpenFile.mock.calls).toEqual([['/work/cove/src/cut.ts', null], ['/work/cove/a.ts', 5], ['c.ts', null]])
  expect(document.querySelector('[aria-expanded=true]')).toBeNull()
})

it('opens a file that a message names, the user’s or an answer’s', async () => {
  const { calls } = show({ conversation: talk([said('u1', 'Look at lib/b.ts'), answered('a1', 'It is in `src/a.ts:12`.')]) })
  for (const name of ['lib/b.ts', 'src/a.ts:12']) expect(fireEvent.click(screen.getByRole('link', { name }))).toBe(false)
  expect(calls.onOpenFile.mock.calls).toEqual([['lib/b.ts', null], ['src/a.ts', 12]])
  expect(calls.onOpenLink).not.toHaveBeenCalled()
})

it('draws the HTML of an answer as its text, and hands its links to the app', async () => {
  const { calls, container } = show({
    conversation: talk([answered('a1', 'See [the page](https://example.com/a) <img src=x onerror=alert(1)> and [this](javascript:alert(1))')])
  })
  expect(container.querySelector('img')).toBeNull()
  const link = screen.getByRole('link', { name: 'the page' })
  // The window goes nowhere, whichever button is pressed.
  expect(fireEvent.click(link)).toBe(false)
  expect(fireEvent(link, new MouseEvent('auxclick', { button: 1, bubbles: true, cancelable: true }))).toBe(false)
  expect(calls.onOpenLink.mock.calls).toEqual([['https://example.com/a'], ['https://example.com/a']])
  expect(screen.getAllByRole('link')).toHaveLength(1)
})

it('copies code, and says when the clipboard refused it', async () => {
  const { calls } = show({ conversation: talk([answered('a1', '```ts\nconst a = 1\n```')]) })
  await press('Copy the code')
  expect(calls.onCopy).toHaveBeenCalledWith('const a = 1')
  await screen.findByRole('button', { name: 'Copied' })
})

it('shows a published artifact by its title and opens it at its version, until it is deleted', async () => {
  const conversation = talk([{ kind: 'artifact', key: 'x1', artifact: { id: 'a7', version: 2 }, tool: tool('x1', 'Bash', 'floti artifact') }])
  const { calls, props, rerender } = show({ conversation, artifacts: new Map([['a7', 'Trim preview']]) })
  await press('Trim preview, version 2')
  expect(calls.onOpenArtifact).toHaveBeenCalledWith({ id: 'a7', version: 2 })
  rerender(<Written {...props} artifacts={new Map()} />)
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Deleted, version 2' }).disabled).toBe(true)
})

it('goes to the child session the agent started, or lists them when there are several', async () => {
  const start = (name: string) => tool(name, 'agents_start', '')
  const { calls } = show({
    conversation: talk([
      { kind: 'started', key: 's1', tools: [start('docs')], children: ['docs'] },
      { kind: 'started', key: 's2', tools: [start('wave'), start('gone')], children: ['wave', 'gone'] }
    ]),
    childSessions: new Map([['docs', { id: 4, label: 'Docs' }], ['wave', { id: 5, label: 'Waveform' }]])
  })
  await press('Started child session Docs')
  expect(screen.queryByText('Waveform')).toBeNull()
  await press('Started 2 child sessions')
  await press('Waveform')
  expect(calls.onOpenChild.mock.calls).toEqual([[4], [5]])
  // There is none of that name any more.
  screen.getByText('gone')
  expect(screen.queryByRole('button', { name: 'gone' })).toBeNull()
})

it('has a message’s pictures and words in one bubble, and pictures alone in one too, sent or on their way', () => {
  const picture = { type: 'image/png', width: 4, height: 3 }
  const items = [outgoing('m1', 'And here', { pictures: [attachment('k1')], pictureCount: 1 }), outgoing('m2', '', { pictures: [attachment('k2')], pictureCount: 1 }), outgoing('m3', '', { pictureCount: 2 })]
  show({ conversation: talk([said('u1', 'Look', { pictures: [picture] }), said('u2', ' ', { pictures: [picture] })]), outbox: { ...EMPTY, items } })
  const bubbles = [...document.querySelectorAll<HTMLElement>('[data-said]')]
  expect(bubbles.map((bubble) => within(bubble).queryAllByLabelText('Picture 1 of 1').length)).toEqual([1, 1, 1, 1, 0])
  expect(bubbles.map((bubble) => bubble.lastElementChild?.textContent?.trim())).toEqual(['Look', '', 'And here', 'Loading…', '2 pictures'])
  expect(screen.getAllByLabelText('Picture 1 of 1')).toHaveLength(4)
})

it('opens a picture large, and goes through a message’s with the arrows', async () => {
  show({ conversation: talk([said('u1', 'Look', { pictures: [{ type: 'image/png', width: 4, height: 3 }, { type: 'image/png', width: 4, height: 3 }] })]) })
  await press('Picture 1 of 2')
  within(screen.getByRole('dialog', { name: 'Picture 1 of 2' }))
  await userEvent.keyboard('{ArrowRight}')
  screen.getByRole('dialog', { name: 'Picture 2 of 2' })
  await userEvent.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()
})

it('sends with Enter and breaks a line with Shift+Enter, and sends nothing while it cannot', async () => {
  const { calls, props, rerender } = show()
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Send' }).disabled).toBe(true)
  await userEvent.type(box(), 'one{Shift>}{Enter}{/Shift}two')
  expect(calls.onSend).not.toHaveBeenCalled()
  expect(calls.onWrite).toHaveBeenLastCalledWith('one\ntwo')
  await userEvent.keyboard('{Enter}')
  expect(calls.onSend).toHaveBeenCalledTimes(1)
  rerender(<Written {...props} live={false} />)
  await userEvent.keyboard('{Enter}')
  expect(calls.onSend).toHaveBeenCalledTimes(1)
})

it('underlines what was improved in what was said', () => {
  const outbox = { ...EMPTY, draft: 'Load them. Then stop.', marks: [{ start: 0, end: 4 }, { start: 11, end: 15 }] }
  const { props, rerender } = show({ outbox })
  const changed = (): (string | null)[] => [...document.querySelectorAll('[data-changed]')].map((each) => each.textContent)
  expect(changed()).toEqual(['Load', 'Then'])
  const same = box()
  rerender(<Written {...props} outbox={EMPTY} />)
  expect(changed()).toEqual([])
  expect(box()).toBe(same)
})

it('offers the commands that match, chosen with the keys, and leaves them with Escape', async () => {
  // As Chromium has it.
  vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => Promise.resolve() as unknown as void)
  const command = (name: string) => ({ name, aliases: [], description: `Does ${name}`, opensScreen: false })
  const { calls } = show({ commands: [command('compact'), command('review'), command('resume')] })
  await press('Commands and skills')
  expect(document.activeElement).toBe(box())
  await userEvent.keyboard('re')
  expect(screen.getAllByRole('option').map(({ textContent }) => textContent)).toEqual(['/reviewDoes review', '/resumeDoes resume'])
  await userEvent.keyboard('{ArrowDown}{Enter}')
  expect(calls.onWrite).toHaveBeenLastCalledWith('/resume ')
  expect(calls.onSend).not.toHaveBeenCalled()
  await userEvent.clear(box())
  await userEvent.type(box(), '/re{Escape}')
  expect(screen.queryByRole('listbox')).toBeNull()
  vi.restoreAllMocks()
})

it('takes pictures from the button, the clipboard and a drop, and takes one out again', async () => {
  const { calls, props, rerender, container } = show()
  const file = new File(['x'], 'a.png', { type: 'image/png' })
  await userEvent.upload(screen.getByLabelText('Pictures'), file)
  fireEvent.paste(box(), { clipboardData: { files: [file] } })
  const chat = container.querySelector('[data-chat]') as Element
  fireEvent.drop(chat, { dataTransfer: { types: ['Files'], files: [file] } })
  expect(calls.onAddPictures.mock.calls).toEqual([[[file]], [[file]], [[file]]])
  rerender(<Written {...props} outbox={{ ...EMPTY, pictures: [attachment('k1')] }} />)
  await press('Remove picture 1')
  expect(calls.onRemovePicture).toHaveBeenCalledWith('k1')
  // A picture alone is something to send.
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Send' }).disabled).toBe(false)
})

it('shows what is queued and what failed, each with what can be done about it', async () => {
  const items = [
    outgoing('m1', 'Then the export', { canSendNow: true }),
    outgoing('m2', 'And this', { behindTyping: true, cancelling: true }),
    outgoing('m3', 'Lost', { standing: 'failed', reason: 'The host said no.', again: true })
  ]
  const { calls } = show({ outbox: { ...EMPTY, items } })
  screen.getByText('Queued behind typing in the terminal')
  expect(screen.getAllByRole('button', { name: /^(Send now|Cancel)$/ }).map(({ textContent }) => textContent)).toEqual(['Send now', 'Cancel'])
  await press('Send now')
  expect(calls.onSendNow).toHaveBeenCalledWith('m1')
  await press('Cancel')
  expect(calls.onCancel).toHaveBeenCalledWith('m1')
  expect(screen.getByRole('alert').textContent).toBe('The host said no.')
  await press('Send again')
  await press('Remove')
  expect(calls.onSendAgain).toHaveBeenCalledWith('m3')
  expect(calls.onDismiss).toHaveBeenCalledWith('m3')
})

it('puts the cursor after a cancelled message that came back, unless the user went elsewhere meanwhile', async () => {
  const items = [outgoing('m1', 'Then the export')]
  const props = chatProps({ outbox: { ...EMPTY, draft: 'and this', items } })
  const { rerender } = render(<Chat {...props} />)
  const came = { ...props, outbox: { ...EMPTY, draft: 'Then the export\n\nand this', back: { caret: 15, spoken: false } } }
  await press('Cancel')
  expect(document.activeElement).toBe(box())
  rerender(<Chat {...came} />)
  expect([box().selectionStart, box().selectionEnd]).toEqual([15, 15])
  const elsewhere = document.body.appendChild(document.createElement('input'))
  elsewhere.focus()
  rerender(<Chat {...came} outbox={{ ...came.outbox, back: { caret: 4, spoken: false } }} />)
  expect(document.activeElement).toBe(elsewhere)
  elsewhere.remove()
})

it('gives the request’s answers, and is itself the one main button then', async () => {
  const state = { promptId: 'p1', standing: 'open' as const, reason: null }
  const { calls, props, rerender } = show({ request: { prompt: PROMPT, state }, outbox: { ...EMPTY, draft: 'and then' } })
  screen.getByText('pnpm test:touch')
  expect(screen.getByRole('button', { name: 'Send' }).className).not.toContain('bg-main')
  await press('Deny')
  await press('Allow once')
  expect(calls.onAnswer.mock.calls).toEqual([
    [PROMPT, 'deny'],
    [PROMPT, 'allowOnce']
  ])
  rerender(<Written {...props} request={{ prompt: PROMPT, state: { ...state, standing: 'asked' } }} />)
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Allow once' }).disabled).toBe(true)
  rerender(<Written {...props} request={{ prompt: { ...PROMPT, answers: [] }, state }} />)
  screen.getByText('Answer this one in the terminal.')
  await press('Open terminal')
  expect(calls.onTerminal).toHaveBeenCalledTimes(1)
})

it('stops the agent while it works, and says how long it has', async () => {
  vi.useFakeTimers({ toFake: ['Date'], now: 200_000 })
  const { calls } = show({ conversation: talk([said('u1', 'Go')]), status: { state: 'working', since: 15_000 }, stop: 'ready' })
  vi.useRealTimers()
  screen.getByText('3m 05s')
  await press('Stop')
  expect(calls.onStop).toHaveBeenCalledTimes(1)
})

it('says why there is no conversation, and how a session ended', async () => {
  const { calls, props, rerender } = show({ conversation: { phase: 'loading', rows: [], earlier: 'none' } })
  screen.getByText('Loading conversation…')
  rerender(<Written {...props} conversation={{ phase: 'unknown', rows: [], earlier: 'none' }} outbox={{ ...EMPTY, items: [outgoing('m1', 'Go on')] }} />)
  screen.getByText('Can’t show this conversation')
  screen.getByText('Go on')
  await press('Open terminal')
  expect(calls.onTerminal).toHaveBeenCalledTimes(1)
  const onResume = vi.fn()
  rerender(<Written {...props} conversation={{ phase: 'none', rows: [], earlier: 'none' }} ended={{ says: 'Ended', onResume }} />)
  screen.getByText('Nothing was said')
  expect(screen.queryByRole('textbox')).toBeNull()
  await press('Resume')
  expect(onResume).toHaveBeenCalledTimes(1)
})

it('keeps what was opened while it is away', async () => {
  const props = chatProps({ conversation: talk([{ kind: 'text', key: 'h1', block: { kind: 'thinking', id: 'h1', at: 1, text: 'Two ends, one clip.' } }]) })
  const first = render(<Chat {...props} />)
  await press('Thought')
  first.unmount()
  render(<Chat {...props} />)
  screen.getByText('Two ends, one clip.')
})

it('says under the box which model answers, where, and how full its context is, and leaves out what is not known', () => {
  const context = { says: 'Context 92%', tone: 'danger' as const }
  const { rerender } = render(<Chat {...chatProps({ facts: { model: 'Opus 5.6', project: 'cove', branch: 'main', context } })} />)
  const line = () => document.querySelector('[data-chat-facts]')
  expect([...(line()?.querySelectorAll('[data-fact]') ?? [])].map((fact) => fact.textContent)).toEqual(['Opus 5.6', 'cove', 'main'])
  expect(line()?.lastElementChild?.textContent).toBe('Context 92%')
  expect(line()?.lastElementChild?.className).toContain('text-danger')
  rerender(<Chat {...chatProps({ facts: { model: null, project: 'cove', branch: null, context: null } })} />)
  expect(line()?.textContent).toBe('cove')
})

it('opens a plugin\u2019s page from the words that stand for it, but not from code', async () => {
  const props = chatProps({
    conversation: talk([said('u', 'Do L-1'), answered('a', '**L-1** is done, not `L-1`:\n\n```\nL-1\n```')]),
    linkedPages: pageFinder([['L-1', 'link one']])
  })
  render(<Chat {...props} />)
  const links = screen.getAllByRole('link', { name: 'L-1' })
  expect(links).toHaveLength(2)
  for (const link of links) await userEvent.click(link)
  expect(vi.mocked(props.actions.onOpenLinked).mock.calls).toEqual([['link one'], ['link one']])
})

it('sends nothing while something is said into the box, and keeps what was written', async () => {
  const props = chatProps({ outbox: { ...EMPTY, draft: 'Load them' } })
  const quiet = { onPress: vi.fn(), onRelease: vi.fn(), onToggle: vi.fn(), onDiscard: vi.fn(), onTurnOn: vi.fn(), onAway: vi.fn(), onCopy: vi.fn(), onDrop: vi.fn() }
  const talking = (doing: 'rest' | 'listening' | 'writing') => ({ doing, heard: new Cell({ levels: [], seconds: 0 }), download: null, says: null, acts: quiet })
  const { rerender } = render(<Chat {...props} />)
  // Where the computer cannot listen there is no microphone.
  expect(screen.queryByRole('button', { name: 'Talk' })).toBeNull()
  for (const doing of ['listening', 'writing'] as const) {
    rerender(<Chat {...props} talk={talking(doing)} />)
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Send' }).disabled).toBe(true)
    await userEvent.type(screen.getByRole('textbox'), '{Enter}')
  }
  expect(props.actions.onSend).not.toHaveBeenCalled()
  expect(screen.getByRole<HTMLTextAreaElement>('textbox').value).toBe('Load them')
  rerender(<Chat {...props} talk={talking('rest')} />)
  await userEvent.type(screen.getByRole('textbox'), '{Enter}')
  expect(props.actions.onSend).toHaveBeenCalledOnce()
})

it.each([
  [{ kind: 'waitingForModel', model: 'Finch Code 8B' }, 'Waiting for Finch Code 8B', undefined],
  [{ kind: 'loadingModel', model: 'Finch Code 8B' }, 'Loading Finch Code 8B', undefined],
  [{ kind: 'readingMessage' }, 'Reading your message', '64%']
] as const)('says what a local model does before it answers: %o', (doing, says, percent) => {
  show({ conversation: talk([said('u1', 'Go')]), status: { state: 'working', since: null, doing, progress: 64 } })
  expect(screen.getByText(says).getAttribute('role')).toBe('status')
  expect(screen.queryByText('64%')?.textContent).toBe(percent)
  expect(screen.queryByText('Working')).toBeNull()
})
