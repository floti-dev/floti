import { describe, expect, it } from 'vitest'
import { listedPiTools, PI_TOOLS, piToolState, typedPiTool, withPiTool } from './piOptions'

describe('a Pi tool turned on or off', () => {
  it('is on or off by its sign, and Pi’s own to decide where it is not named', () => {
    const tools = ['+grep', '-bash']
    expect(['grep', 'bash', 'read'].map((name) => piToolState(tools, name))).toEqual(['on', 'off', null])
  })

  it('changes that tool alone, and is taken out for the default', () => {
    expect(withPiTool(['+grep', '-bash'], 'grep', 'off')).toEqual(['-bash', '-grep'])
    expect(withPiTool(['+grep', '-bash'], 'bash', null)).toEqual(['+grep'])
  })

  it('is one exact name as it is typed, a sign from habit read as it says', () => {
    expect([' deploy ', '+deploy', '-mcp__docs__find'].map(typedPiTool)).toEqual([
      { name: 'deploy', state: 'on' },
      { name: 'deploy', state: 'on' },
      { name: 'mcp__docs__find', state: 'off' }
    ])
    for (const refused of ['mcp__docs__*', '-*', 'a, b', 'a b', '--bash', '+']) expect(typedPiTool(refused), refused).toBeNull()
  })

  it('is listed after Pi’s own where it is an extension’s', () => {
    expect(listedPiTools(['-bash', '+deploy'])).toEqual([...PI_TOOLS, 'deploy'])
  })
})
