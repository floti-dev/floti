import { expect, it } from 'vitest'
import { type CrashMember, isCrash } from './crash'

it.each<[string, Partial<CrashMember>, boolean]>([
  ['exited by itself with a failure', { endedBy: 'exited' }, true],
  ['on a host that does not say who ended it', {}, true],
  ['with a code the system wraps', { endedBy: 'exited', exitCode: -1073741819 }, true],
  ['exited cleanly', { endedBy: 'exited', exitCode: 0 }, false],
  ['with no code seen', { endedBy: 'exited', exitCode: null }, false],
  ['stopped by a person', { endedBy: 'person', stopped: true }, false],
  ['stopped by its parent', { endedBy: 'parent' }, false],
  ['stopped by Floti', { endedBy: 'floti' }, false],
  ['stopped on a host that does not say by whom', { stopped: true }, false],
  ['still running', { status: 'running' }, false],
  ['lost with its host', { status: 'lost' }, false]
])('a session %s', (_, more, crashed) => {
  expect(isCrash({ status: 'exited', exitCode: 3, ...more })).toBe(crashed)
})
