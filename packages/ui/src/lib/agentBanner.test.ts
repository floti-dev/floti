import { describe, expect, it } from 'vitest'
import type { AgentSetup } from '@floti/core/types'
import { agentBanner } from './agentBanner'

const agent = (over: Partial<AgentSetup>): AgentSetup => ({
  id: 'claude-code',
  name: 'Claude Code',
  installed: true,
  path: '/bin/claude',
  source: 'discovered',
  version: '2.1.225',
  semver: '2.1.225',
  tested: true,
  testedRange: { min: '2.1.0', max: '2.2.0' },
  configDir: '/home/you/.claude',
  configDirExists: true,
  auth: 'authenticated',
  authSignal: 'credentials present',
  error: null,
  ...over
})

describe('agentBanner', () => {
  it('says nothing for no agent: no answer yet, or the host could not be read', () => {
    expect(agentBanner(null)).toBeNull()
  })

  it('says missing only when the host answered with no program', () => {
    expect(agentBanner(agent({ installed: false, path: null, version: null, source: null, error: 'not on PATH' }))).toBe(
      'missing'
    )
  })

  it('says unanswered when the program was found but gave no version', () => {
    expect(agentBanner(agent({ installed: false, version: null, semver: null, tested: false }))).toBe('unanswered')
  })

  it('says outside-range when the version is not one its backend was tested against', () => {
    expect(agentBanner(agent({ tested: false }))).toBe('outside-range')
  })

  it('says nothing for an agent whose backend declares no tested range', () => {
    expect(agentBanner(agent({ tested: false, testedRange: { min: '', max: '' } }))).toBeNull()
  })

  it('says nothing for a found, tested agent', () => {
    expect(agentBanner(agent({}))).toBeNull()
  })
})
