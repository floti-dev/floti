// Types for programs.mjs, for the TypeScript that writes the fakes.

export interface FakeAgent {
  /** The program's name as an install gives it. */
  program: string
  /** The script in this folder that stands in for it. */
  script: string
  /** The npm package it is installed as, for a fake written in npm's layout. */
  npmPackage?: string
  /** The script in that package its program runs, where it is not `bin/<program>.js`. */
  bin?: string
}

export type FakeBackend = 'claude-code' | 'codex' | 'antigravity' | 'pi' | 'opencode' | 'other-agent'

export const FAKE_AGENTS: Readonly<Record<FakeBackend, Readonly<FakeAgent>>>

export function writeFakeAgent(
  bin: string,
  backend: FakeBackend,
  options?: { node?: string; platform?: NodeJS.Platform }
): string
