import { expect, it } from 'vitest'
import type { FileEdit, SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { answeredWhat, headingOf, wantsLine } from './prompt'

const prompt = (more: Partial<SessionPrompt>): SessionPrompt => ({
  id: 'p',
  action: 'run',
  tool: 'Bash',
  text: 'pnpm test\n  --run',
  answers: ['allowOnce', 'deny'],
  ...more
})
const file: FileEdit = { path: 'src/a.ts', change: 'changed', added: 1, removed: 0, hunks: [], truncated: false }
const edit = prompt({ action: 'edit', tool: 'Edit', text: 'src/pages/checkout.ts' })
const fetch = prompt({ action: 'other', tool: 'WebFetch', text: 'https://example.com' })

it('says in a list what a session wants, on one line, where that is a command or an edit', () => {
  expect(wantsLine(prompt({}))).toBe('Wants to run pnpm test --run')
  expect(wantsLine(edit)).toBe('Wants to edit checkout.ts')
  expect(wantsLine({ ...edit, edits: [file, file] })).toBe('Wants to edit 2 files')
  expect(wantsLine(fetch)).toBeNull()
})

it('heads a card with who asks and for what', () => {
  expect(headingOf(prompt({}), 'Claude Code')).toBe('Claude Code wants to run')
  expect(headingOf(edit, 'Codex')).toBe('Codex wants to edit')
  expect(headingOf(fetch, 'Claude Code')).toBe('Claude Code wants to use WebFetch')
  expect(headingOf({ ...fetch, answers: [] }, 'Claude Code')).toBe('Claude Code is asking in its own menu')
})

it('says what was answered', () => {
  expect(answeredWhat(prompt({}), '/w')).toEqual({ text: 'pnpm test --run', mono: true })
  expect(answeredWhat({ ...edit, text: '/w/src/checkout.ts' }, '/w')).toEqual({ text: 'Edit src/checkout.ts', mono: false })
  expect(answeredWhat({ ...fetch, text: '' }, '/w')).toEqual({ text: 'WebFetch', mono: false })
})
