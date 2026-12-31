import { describe, expect, it } from 'vitest'
import { backendName, describeAgents, isBackendId, type AgentStatus } from './hostAgents'

const installed = (signedIn: AgentStatus['signedIn'], more: Partial<AgentStatus> = {}): AgentStatus => ({
  installed: true,
  version: '2.1.241 (Claude Code)',
  semver: '2.1.241',
  signedIn,
  signInSignal: 'credentials file',
  error: null,
  ...more
})

const missing: AgentStatus = {
  installed: false,
  version: null,
  semver: null,
  signedIn: { state: 'unknown' },
  signInSignal: 'not installed',
  error: 'claude was not found on PATH'
}

describe('the agents on a host being added', () => {
  it('S22: Claude Code installed and signed in, with the version it reported', () => {
    expect(describeAgents({ 'claude-code': installed({ state: 'known', value: true }) }, 'linux')).toEqual([
      { id: 'claude-code', name: 'Claude Code', version: 'claude 2.1.241', installed: true, signIn: 'signedIn', fix: null }
    ])
  })

  it('S23: not installed names the line to install it there, by that computer’s OS', () => {
    expect(describeAgents({ 'claude-code': missing }, 'linux')[0]).toMatchObject({
      installed: false,
      fix: 'Install it there with curl -fsSL https://claude.ai/install.sh | bash'
    })
    expect(describeAgents({ 'claude-code': missing }, 'windows')[0]?.fix).toBe(
      'Install it there with irm https://claude.ai/install.ps1 | iex'
    )
  })

  it('S23: not signed in names its login command', () => {
    expect(describeAgents({ 'claude-code': installed({ state: 'known', value: false }) }, 'linux')[0]).toMatchObject({
      signIn: 'notSignedIn',
      fix: 'Run claude there once, in a terminal.'
    })
  })

  it('S23: a sign-in it cannot tell is Unknown, saying why', () => {
    const row = describeAgents(
      { 'claude-code': installed({ state: 'unknown' }, { signInSignal: 'no sign-in check' }) },
      'macos'
    )[0]
    expect(row).toMatchObject({ signIn: 'unknown' })
    expect(row?.fix).toContain('no sign-in check')
  })

  it('Antigravity is named, with agy, its installer and its own login line', () => {
    const agy = installed({ state: 'known', value: false }, { version: '1.6.0', semver: '1.6.0' })
    expect(describeAgents({ antigravity: agy }, 'linux')[0]).toEqual({
      id: 'antigravity',
      name: 'Antigravity',
      version: 'agy 1.6.0',
      installed: true,
      signIn: 'notSignedIn',
      fix: 'Run agy login there once, in a terminal.'
    })
    expect(describeAgents({ antigravity: missing }, 'windows')[0]?.fix).toBe(
      'Install it there with irm https://antigravity.google/cli/install.ps1 | iex'
    )
  })

  it('Pi is named, with its npm install and pi itself to sign in with', () => {
    const pi = installed({ state: 'known', value: false }, { version: '1.12.0', semver: '1.12.0' })
    expect(describeAgents({ pi }, 'macos')[0]).toMatchObject({
      name: 'Pi',
      version: 'pi 1.12.0',
      fix: 'Run pi there once, in a terminal.'
    })
    expect(describeAgents({ pi: missing }, 'windows')[0]?.fix).toBe(
      'Install it there with npm install -g --ignore-scripts @earendil-works/pi-coding-agent'
    )
  })

  it('OpenCode is named, with its npm install and its own sign-in command', () => {
    const opencode = installed({ state: 'known', value: false }, { version: '2.7.0', semver: '2.7.0' })
    expect(describeAgents({ opencode }, 'linux')[0]).toMatchObject({
      name: 'OpenCode',
      version: 'opencode 2.7.0',
      fix: 'Run opencode auth login there once, in a terminal.'
    })
    expect(describeAgents({ opencode: missing }, 'windows')[0]?.fix).toBe('Install it there with npm install -g @opencode/cli')
  })

  it('an agent Floti has no table entry for is listed by its id, with no command named', () => {
    expect(describeAgents({ other: { ...missing } }, 'linux')).toEqual([
      { id: 'other', name: 'other', version: null, installed: false, signIn: 'unknown', fix: 'other is not installed there.' }
    ])
  })
})

describe('a backend as a row names it', () => {
  it('names the backends Floti knows and the plain terminal, and gives any other by its id, which is machine data', () => {
    expect(backendName('claude-code')).toBe('Claude Code')
    expect(backendName('shell')).toBe('Terminal')
    expect(backendName('codex')).toBe('Codex')
    expect(isBackendId('Codex')).toBe(false)
    expect(backendName('antigravity')).toBe('Antigravity')
    expect(isBackendId('Antigravity')).toBe(false)
    expect(backendName('other-agent')).toBe('other-agent')
    // An id that names a property of every object is still just an id.
    expect(backendName('constructor')).toBe('constructor')
    expect(backendName('__proto__')).toBe('__proto__')
    expect(isBackendId(backendName('claude-code'))).toBe(false)
    expect(isBackendId(backendName('shell'))).toBe(false)
    expect(isBackendId(backendName('other-agent'))).toBe(true)
  })
})
