// The agents a `pnpm dev --drive` window runs: the fakes in `test/fake-agents`,
// never a real agent.
//
// A driven window is one an agent clicks through, and a session it starts, a
// restore, a History resume or an agent-started child would otherwise run the
// real `claude` and spend the user's account on it. So each fake is written as
// a program under the dev run's own folder and chosen in the dev database,
// after its copy from the installed app and on every launch, with the carry
// of host settings asked for again: main's first connect carries that choice
// to the dev host before anything can launch, and the host starts a chosen
// program as given, never one it finds by name.
//
// Claude Code's config folder moves with it (`CLAUDE_CONFIG_DIR`), to a folder
// beside the fakes, so what the fake writes (its session records, history and
// transcripts) never lands in the real `~/.claude`. That folder starts with
// the onboarding record a signed-in CLI leaves, which is all the desktop reads of a
// sign-in, and is kept across launches so a fake conversation can be resumed;
// `--fresh` starts it over.
//
// Codex's config folder moves the same way (`CODEX_HOME`), and its fake
// refuses to run without it, so nothing it writes lands in the real
// `~/.codex`. The fake is written in npm's layout, as the real one is
// installed.
//
// The other fake agent is a second backend, so the launcher's and the profile
// editor's Backend pickers can be walked. Only a host built with the `testkit`
// feature has it (`dev-host.mjs` builds the dev host so), and only where the
// window's environment names its folder in `DRIVE_AGENT_ENV`, beside Claude
// Code's; its program is chosen in the dev database as Claude Code's is.

import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { carryHostSettingsAgain, openStore, settleWalkthrough, writeSettings, type AppSettings } from '@floti/core'
import { FAKE_AGENTS, writeFakeAgent, type FakeBackend } from '../../../test/fake-agents/programs.mjs'

/**
 * The variable that gives a dev host the other fake agent as a second backend,
 * naming the folder it keeps its conversations in (`DRIVE_AGENT_ENV` in the
 * host's `session/env.rs`, which keeps it from every session).
 */
export const DRIVE_AGENT_ENV = 'FLOTI_DRIVE_OTHER_AGENT'

export interface DriveAgent {
  backend: FakeBackend
  /** The fake's program, chosen in the dev database. */
  program: string
}

export interface DriveAgents {
  agents: DriveAgent[]
  /** Claude Code's config folder for the dev window, beside the fakes. */
  claudeConfigDir: string
  /** The other agent's folder for its conversations, beside the fakes. */
  otherAgentHome: string
  /** Codex's config folder for the dev window, beside the fakes. */
  codexHome: string
  /** What the dev window's environment gets, so its host and sessions get it too. */
  env: Record<string, string>
}

export interface DriveAgentsOptions {
  /** Start the fakes' folder over, as `--fresh` starts the database over. */
  fresh: boolean
  /** The Node each fake runs under; this one by default. */
  node?: string
  platform?: NodeJS.Platform
}

/**
 * Writes every fake under `<root>/fake-agents` and chooses each in
 * `<dataDir>/desktop.db`, whatever the copied database chose.
 */
export function prepareDriveAgents(root: string, dataDir: string, options: DriveAgentsOptions): DriveAgents {
  const folder = join(root, 'fake-agents')
  if (options.fresh) rmSync(folder, { recursive: true, force: true })
  const bin = join(folder, 'bin')
  const claudeConfigDir = join(folder, 'claude')
  const otherAgentHome = join(folder, 'other-agent')
  const codexHome = join(folder, 'codex')
  mkdirSync(bin, { recursive: true })
  mkdirSync(codexHome, { recursive: true })
  mkdirSync(claudeConfigDir, { recursive: true })
  mkdirSync(otherAgentHome, { recursive: true })

  const onboarding = join(claudeConfigDir, '.claude.json')
  if (!existsSync(onboarding)) {
    writeFileSync(onboarding, JSON.stringify({ hasCompletedOnboarding: true, userID: 'floti-dev-drive' }))
  }

  const write = {
    ...(options.node === undefined ? {} : { node: options.node }),
    ...(options.platform === undefined ? {} : { platform: options.platform })
  }
  const backends = Object.keys(FAKE_AGENTS) as FakeBackend[]
  const agents = backends.map((backend) => ({ backend, program: writeFakeAgent(bin, backend, write) }))

  // Each backend's program, chosen in the desktop by its id.
  const patch: Partial<AppSettings> = {
    backendPaths: Object.fromEntries(agents.map(({ backend, program }) => [backend, program]))
  }
  const store = openStore({ file: join(dataDir, 'desktop.db') })
  try {
    // When this open makes the database (`--fresh`), it is the device's first
    // open, not the app's, so it settles what a first start settles: the
    // window then opens on the walkthrough.
    settleWalkthrough(store)
    writeSettings(store, patch)
    // The program is the host's setting: main's next connect carries it there.
    carryHostSettingsAgain(store)
  } finally {
    store.close()
  }

  return {
    agents,
    claudeConfigDir,
    otherAgentHome,
    codexHome,
    env: { CLAUDE_CONFIG_DIR: claudeConfigDir, CODEX_HOME: codexHome, [DRIVE_AGENT_ENV]: otherAgentHome }
  }
}
