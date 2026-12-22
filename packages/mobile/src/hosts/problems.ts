import type { Host, HostProblem } from '../runtime/types'
import { targetOf } from './address'

/** A problem as the app words it. */
export interface Explained {
  /** What is wrong, in one line. */
  readonly title: string
  /** What the user can do, or what Floti does by itself. */
  readonly todo: string
  /** A command to run on that computer. */
  readonly command?: string
  /** What tells one case from another, to compare or to pass on. */
  readonly details?: readonly { readonly label: string; readonly value: string }[]
  /** The phone's key is what is missing there. */
  readonly needsKey?: boolean
}

const REASON = 'Reason'

/** `retries` is false for a host that is tried only when the user asks, as one being added is. */
export function explain(problem: HostProblem, host: Host, retries = true): Explained {
  const { name, address } = host
  switch (problem.kind) {
    case 'noNetwork':
      return { title: 'This phone has no network', todo: retries ? 'Floti connects when the network is back.' : 'Connect it to a network, then try again.' }
    case 'unreachable':
      return {
        title: `${name} did not answer`,
        todo: `Check that it is on and awake, that its SSH server runs on port ${address.port}, and that this phone is on the same network or VPN.`,
        details: [{ label: REASON, value: problem.reason }]
      }
    case 'noCommonAlgorithm':
      return {
        title: `${name}’s SSH server is too old`,
        todo: 'It offers no key or cipher that Floti accepts. Update it, or give it an Ed25519 host key, then try again.',
        details: [{ label: REASON, value: problem.reason }]
      }
    case 'sshKeyRefused':
      return {
        title: `${name} did not accept this phone’s key`,
        todo: `Add the key there for the user ${address.user}, then try again.`,
        needsKey: true
      }
    case 'sshHostKeyChanged':
      return {
        title: `${name} has a different SSH key`,
        todo: `Floti stopped, because another computer may be answering in its place. If you know why the key changed, such as a new system there, remove ${name} and add it again.`,
        details: [
          { label: 'Pinned', value: problem.pinned },
          { label: 'Now', value: problem.offered }
        ]
      }
    case 'hostKeyChanged':
      return {
        title: `The Floti host on ${name} has a different key`,
        todo: `Floti stopped, because another host may be answering in its place. If you know why the key changed, such as Floti’s data being removed there, remove ${name} and add it again.`,
        details: [
          { label: 'Pinned', value: problem.pinned },
          ...(problem.offered === undefined ? [] : [{ label: 'Now', value: problem.offered }])
        ]
      }
    case 'flotiNotFound':
      return {
        title: `Floti is not on ${name}`,
        todo: `Install it there for the user ${address.user} from floti.dev, then try again.`
      }
    case 'noHostRunning':
      return {
        title: `Floti is not running on ${name}`,
        todo: 'Open Floti there, or start its host with this command.',
        command: 'floti host'
      }
    case 'versionMismatch':
      return problem.update === 'app'
        ? {
            title: 'This app is too old',
            todo: `${name} runs a newer Floti than this app can talk to. Update Floti on this phone, then try again.`
          }
        : {
            title: `Floti on ${name} is too old`,
            todo: 'Update it there with this command, then try again.',
            command: 'floti update'
          }
    case 'signingFailed':
      return {
        title: 'This phone could not use its key',
        todo: 'Unlock the phone and try again.',
        details: [{ label: REASON, value: problem.reason }]
      }
    case 'hostClosed':
      return { title: `Floti stopped on ${name}`, todo: 'Floti connects again when it runs there.' }
    case 'lost':
      return {
        title: `The connection to ${name} was lost`,
        todo: 'Floti connects again by itself.',
        details: [{ label: REASON, value: problem.reason }]
      }
    case 'failed':
      return {
        title: `Connecting to ${targetOf(address)} failed`,
        todo: 'Try again. If it keeps failing, the reason below says where it stopped.',
        details: [{ label: REASON, value: problem.reason }]
      }
  }
}
