import type { HostProblem } from './types'

const FIRST_WAIT = 1_000
const LONGEST_WAIT = 30_000

/** How long to wait before the next attempt after `failures` in a row: none, then 1 s doubling to 30 s. */
export function waitAfter(failures: number): number {
  return failures === 0 ? 0 : Math.min(FIRST_WAIT * 2 ** (failures - 1), LONGEST_WAIT)
}

/** The problems an attempt can only meet again until the user has done something about them. */
const FOR_THE_USER: ReadonlySet<HostProblem['kind']> = new Set([
  'noCommonAlgorithm',
  'sshKeyRefused',
  'sshHostKeyChanged',
  'hostKeyChanged',
  'flotiNotFound',
  'versionMismatch',
  'notLetIn',
  'codeSpent'
])

export function onlyTheUserCanFix(problem: HostProblem): boolean {
  return FOR_THE_USER.has(problem.kind)
}

/** Whether the host lets the phone in only with a new code. */
export function needsNewCode(problem: HostProblem): boolean {
  return problem.kind === 'notLetIn' || problem.kind === 'codeSpent'
}

/** Whether the host is not the one that was pinned: going on takes removing and adding it. */
export function isAnotherHost(problem: HostProblem): boolean {
  return problem.kind === 'sshHostKeyChanged' || problem.kind === 'hostKeyChanged'
}
