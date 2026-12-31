/**
 * The agents on a host being added, as the add-a-host dialog lists them.
 *
 * Pure by construction and re-exported through `types.ts`. Each agent is
 * judged on that computer by the host, with the agent's own check: its
 * version command for whether it is installed, and for its sign-in, its own
 * status command where it has one or its sign-in artefacts existing where it
 * does not (`crates/host/src/agent`). No credential's contents are read, sent
 * or shown: what arrives here is the host's `setup:status` answer, and this
 * module only words it.
 *
 * A missing agent or sign-in names the command to run there, from the table
 * below, keyed by the backend's id.
 */

import type { FlotiOs } from './hostInstall'

/** What `setup:status` says of one backend: the fields the dialog reads (`BackendStatus` in floti-protocol). */
export interface AgentStatus {
  installed: boolean
  version: string | null
  semver: string | null
  signedIn: { state: 'known'; value: boolean } | { state: 'unknown' }
  /** Which signal decided `signedIn`. */
  signInSignal: string
  error: string | null
}

/**
 * Whether an agent is signed in. `unknown` is a real answer, not a
 * placeholder: an agent whose credential lives in a store Floti has no
 * business opening, or that has no way to say, is Unknown.
 */
export type AgentAuth = 'authenticated' | 'unauthenticated' | 'unknown'

/**
 * What a host's setup found of one agent backend, as setup, Settings and the
 * version banner show it: one per backend the host has an adapter for, in
 * the host's order, Claude Code first.
 *
 * Carries no credential and never will. `auth` is decided from a sign-in
 * artefact existing, never from opening one, and the remedy for
 * `unauthenticated` is the agent's own sign-in command, run by the user.
 */
export interface AgentSetup {
  /** The backend's id, such as `claude-code`. */
  id: string
  /** What the host calls it, such as "Claude Code". */
  name: string
  /** Whether an executable was found and answered its version command. */
  installed: boolean
  /** The executable, or null when there is not one. */
  path: string | null
  /** `setting` when the user picked it, `discovered` when the host found it. */
  source: 'setting' | 'discovered' | null
  /** The executable's own version output. */
  version: string | null
  /** The `x.y.z` parsed out of it, or null if it did not carry one. */
  semver: string | null
  /** Whether that version is inside the range the host's backend was tested against. */
  tested: boolean
  /** That range; both empty for a backend that declares none. */
  testedRange: { min: string; max: string }
  /** The agent's config folder, or null for one without. */
  configDir: string | null
  configDirExists: boolean
  auth: AgentAuth
  /** Which signal decided `auth`, so a surface can be specific about why. */
  authSignal: string
  /** What went wrong locating or running it, if anything. */
  error: string | null
}

/** Whether an agent's version is one its backend was tested against: false for one that declares no range. */
export function agentHasTestedRange(agent: Pick<AgentSetup, 'testedRange'>): boolean {
  return agent.testedRange.min !== '' || agent.testedRange.max !== ''
}

/** The commands that put an agent right on a host's computer, run there by the user. */
export interface AgentFix {
  /** What every surface calls the agent. */
  name: string
  /** The program its version line is named after: `claude 2.1.241`. */
  command: string
  /** The line that installs it, by the OS of the computer it goes on. */
  install: { posix: string; windows: string }
  /** The command that signs it in. */
  login: string
}

/** The backend id the host knows Claude Code by: the launcher's default. */
export const CLAUDE_CODE_BACKEND = 'claude-code'

/**
 * The host's plain backend, which runs a command line as a plain session: a
 * command child, and an agent file with a command line. It has no status,
 * tools, rules or history of its own.
 */
export const PLAIN_BACKEND = 'shell'

/**
 * The shape of a backend's id as a setting may name one (`defaultBackend`):
 * a letter or digit, then letters, digits, dots, underscores and dashes, 64
 * at most. The host's ids (`claude-code`, `codex`, `antigravity`) all fit it.
 */
export const BACKEND_ID_PATTERN = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/

/**
 * What a session's row, the sessions list and History call the backend that
 * ran it, where no descriptor is at hand: the agent's name Floti knows, a
 * plain session for the plain backend, else the host's id for it.
 */
export function backendName(id: string): string {
  if (id === PLAIN_BACKEND) return PLAIN_NAME
  // Own keys only: an id the host sends is never looked up on the prototype.
  if (Object.hasOwn(AGENT_FIXES, id)) return AGENT_FIXES[id]!.name
  return Object.hasOwn(OTHER_AGENT_NAMES, id) ? OTHER_AGENT_NAMES[id]! : id
}

/** What Floti calls an agent CLI it knows by name but has no install or sign-in help for. */
const OTHER_AGENT_NAMES: Readonly<Record<string, string>> = { codex: 'Codex' }

/** What a row calls the plain backend. */
const PLAIN_NAME = 'Terminal'

/**
 * Whether `shown`, a backend as `backendName` names it, is the host's id for
 * a backend Floti has no name for: machine data, which a row sets in mono.
 */
export function isBackendId(shown: string): boolean {
  return (
    shown !== PLAIN_NAME &&
    !Object.values(AGENT_FIXES).some((fix) => fix.name === shown) &&
    !Object.values(OTHER_AGENT_NAMES).includes(shown)
  )
}

/** Each backend Floti knows, by its id (`CLAUDE_CODE_BACKEND`). */
export const AGENT_FIXES: Readonly<Record<string, AgentFix>> = {
  'claude-code': {
    name: 'Claude Code',
    command: 'claude',
    install: {
      posix: 'curl -fsSL https://claude.ai/install.sh | bash',
      windows: 'irm https://claude.ai/install.ps1 | iex'
    },
    login: 'claude'
  },
  // The install lines are the Setup section of Antigravity's own Quickstart,
  // https://antigravity.google/docs/getting-started?tab=cli.
  antigravity: {
    name: 'Antigravity',
    command: 'agy',
    install: {
      posix: 'curl -fsSL https://antigravity.google/cli/install.sh | bash',
      windows: 'irm https://antigravity.google/cli/install.ps1 | iex'
    },
    login: 'agy login'
  },
  // The npm line of Pi's own README, the same on every system.
  pi: {
    name: 'Pi',
    command: 'pi',
    install: {
      posix: 'npm install -g --ignore-scripts @earendil-works/pi-coding-agent',
      windows: 'npm install -g --ignore-scripts @earendil-works/pi-coding-agent'
    },
    login: 'pi'
  },
  // The npm line of OpenCode's own README, the same on every system. Version 1
  // is another package with the same command.
  opencode: {
    name: 'OpenCode',
    command: 'opencode',
    install: {
      posix: 'npm install -g @opencode/cli',
      windows: 'npm install -g @opencode/cli'
    },
    login: 'opencode auth login'
  }
}

/** One agent's row on the added screen. */
export interface AgentRow {
  id: string
  name: string
  /** `claude 2.1.241`, or null when it is not installed. */
  version: string | null
  installed: boolean
  signIn: 'signedIn' | 'notSignedIn' | 'unknown'
  /** What to do there, or null when nothing is needed. */
  fix: string | null
}

/**
 * The rows for each backend a host answered for, in the order it listed them.
 * `os` is that computer's, for the install line; null when it is not known,
 * which names the POSIX line.
 */
export function describeAgents(backends: Readonly<Record<string, AgentStatus | undefined>>, os: FlotiOs | null): AgentRow[] {
  const rows: AgentRow[] = []
  for (const [id, status] of Object.entries(backends)) {
    if (status === undefined) continue
    const known = AGENT_FIXES[id]
    const name = known?.name ?? id
    if (!status.installed) {
      const line = known === undefined ? null : os === 'windows' ? known.install.windows : known.install.posix
      rows.push({
        id,
        name,
        version: null,
        installed: false,
        signIn: 'unknown',
        fix:
          line === null
            ? `${name} is not installed there.`
            : `Install it there with ${line}`
      })
      continue
    }
    const number = status.semver ?? status.version
    const version = number === null ? null : known === undefined ? number : `${known.command} ${number}`
    if (status.signedIn.state === 'unknown') {
      const why = status.error ?? status.signInSignal
      rows.push({ id, name, version, installed: true, signIn: 'unknown', fix: `Floti can’t tell whether it is signed in there: ${why}` })
    } else if (!status.signedIn.value) {
      const login = known?.login
      rows.push({
        id,
        name,
        version,
        installed: true,
        signIn: 'notSignedIn',
        fix:
          login === undefined
            ? `${name} is not signed in there.`
            : `Run ${login} there once, in a terminal.`
      })
    } else {
      rows.push({ id, name, version, installed: true, signIn: 'signedIn', fix: null })
    }
  }
  return rows
}
