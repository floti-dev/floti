import { describe, expect, it } from 'vitest'
import type { InstalledBackend } from '@floti/core/types'
import { startOrder } from './launchBackends'

const backend = (id: string, name: string): InstalledBackend => ({ id, name, models: [], efforts: [], auto: false })
const CLAUDE = backend('claude-code', 'Claude Code')
const CODEX = backend('codex', 'Codex')

describe('startOrder', () => {
  it('puts first the backend the host says a start that names none runs on', () => {
    // The default is Claude Code, which is not ready on the host: it starts Codex.
    expect(startOrder({ backends: [CLAUDE, CODEX], startsOn: 'codex' }, 'claude-code')).toEqual([CODEX, CLAUDE])
  })

  it('puts the default agent CLI first from a host that does not say', () => {
    expect(startOrder({ backends: [CLAUDE, CODEX] }, 'codex')).toEqual([CODEX, CLAUDE])
    expect(startOrder({ backends: [CLAUDE, CODEX] }, 'claude-code')).toEqual([CLAUDE, CODEX])
  })

  it('offers nothing while the host has not been read', () => {
    expect(startOrder(undefined, 'claude-code')).toEqual([])
  })
})
