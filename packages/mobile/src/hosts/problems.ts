import type { Host, HostProblem, KeyFailure } from '../runtime/types'

/** A problem as the app words it. */
export interface Explained {
  /** What is wrong, in one line. */
  readonly title: string
  /** What the user can do, or what Floti does by itself, where the title does not say it. */
  readonly todo?: string
  /** A command to run on that computer. */
  readonly command?: string
  /** The key a host had before and the one it has now, to compare. */
  readonly keys?: readonly { readonly label: string; readonly value: string }[]
  /** The core's own sentence, for who asks for the details. */
  readonly reason?: string
  /** The phone's key is what is missing there. */
  readonly needsKey?: boolean
  /** A new code may put it right. */
  readonly offersCode?: boolean
}

/** `retries` is false for a host that is tried only when the user asks, as one being added is. */
export function explain(problem: HostProblem, host: Host, retries = true): Explained {
  const { name } = host
  const user = host.address?.user ?? 'you'
  switch (problem.kind) {
    case 'noNetwork':
      return { title: 'No network', todo: retries ? 'Floti connects when it’s back.' : 'Connect this phone, then try again.' }
    case 'unreachable':
      return {
        title: `${name} didn’t answer`,
        todo: host.door
          ? 'Check that it’s on and Floti is running. If its relay changed, scan a new code.'
          : 'Check that it’s on with SSH running, and that this phone is on its network or VPN.',
        reason: problem.reason,
        offersCode: host.door !== undefined
      }
    case 'noCommonAlgorithm':
      return { title: `${name}’s SSH is too old`, todo: 'Update it, then try again.', reason: problem.reason }
    case 'sshKeyRefused':
      return {
        title: `${name} doesn’t know this phone`,
        todo: `Add this phone’s key for ${user}, then try again.`,
        needsKey: true
      }
    case 'sshHostKeyChanged':
      return {
        title: `${name}’s SSH key changed`,
        todo: `Another computer may be answering. If you reinstalled ${name}, ${retries ? 'remove it' : 'go back'} and add it again.`,
        keys: [
          { label: 'Before', value: problem.pinned },
          { label: 'Now', value: problem.offered }
        ]
      }
    case 'routeElsewhere':
      return {
        title: `${name} didn’t answer`,
        todo: `From anywhere, the SSH port in Settings leads to another server. Set the right one in Floti on ${name}, under Hosts.`
      }
    case 'hostKeyChanged':
      return {
        title: `Floti’s key on ${name} changed`,
        todo: `Another host may be answering. If you reset Floti there, remove ${name} and add it again.`,
        keys: [
          { label: 'Before', value: problem.pinned },
          ...(problem.offered === undefined ? [] : [{ label: 'Now', value: problem.offered }])
        ]
      }
    case 'flotiNotFound':
      return { title: `Floti isn’t installed for ${user} on ${name}`, todo: 'Get it from floti.dev, then try again.' }
    case 'noHostRunning':
      return { title: `Floti isn’t running on ${name}`, todo: 'Open it there, or run this.', command: 'floti host' }
    case 'versionMismatch':
      return problem.update === 'app'
        ? { title: 'This app needs an update', todo: `${name} runs a newer Floti.` }
        : { title: `Floti on ${name} needs an update`, todo: 'Run this there, then try again.', command: 'floti update' }
    case 'notLetIn':
      return { title: 'This phone was removed', offersCode: true }
    case 'codeSpent':
      return { title: 'This code was used or is too old', offersCode: true }
    case 'hostFull':
      return { title: `${name} has too many connections` }
    case 'signingFailed':
      return { title: 'This phone couldn’t use its key', todo: 'Unlock it, then try again.', reason: problem.reason }
    case 'hostClosed':
      return { title: `Floti stopped on ${name}`, todo: 'It connects again when Floti runs there.' }
    case 'lost':
      return { title: `Lost the connection to ${name}`, todo: 'Reconnecting.', reason: problem.reason }
    case 'failed':
      return { title: `Couldn’t connect to ${name}`, todo: 'Try again.', reason: problem.reason }
  }
}

/** Why a password did not add the phone's key to the computer called `name`. */
export function explainKey(failure: KeyFailure, name: string): { readonly title: string; readonly reason?: string } {
  switch (failure.kind) {
    case 'wrongPassword':
      return { title: 'That password didn’t work.' }
    case 'noPassword':
      return { title: `${name} doesn’t take a password over SSH.` }
    case 'notAdded':
      return { title: `Couldn’t add the key on ${name}`, reason: failure.reason }
  }
}
