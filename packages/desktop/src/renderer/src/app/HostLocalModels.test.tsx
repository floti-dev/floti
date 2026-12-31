import { act, render, screen } from '@testing-library/react'
import { useContext } from 'react'
import { expect, it, vi } from 'vitest'
import type { LocalModelsState } from '@floti/core/types'
import { LocalModelsContext } from '@floti/ui'
import type { DesktopBridge } from '../../../shared/ipc'
import { HostLocalModels } from './HostLocalModels'

vi.mock('./bridge', () => ({ bridgeFor: vi.fn() }))

function Heard(): React.JSX.Element {
  const local = useContext(LocalModelsContext)
  return <p>{local === null ? 'nothing' : `looking ${String(local.state.looking)}`}</p>
}

it('gives the pickers inside what its host says, and nothing where the host says nothing', () => {
  let tell: (state: LocalModelsState | null) => void = () => undefined
  const stop = vi.fn()
  const followed: string[] = []
  const bridges = (host: string): DesktopBridge =>
    ({
      on: (channel: string, listener: typeof tell) => {
        followed.push(`${host} ${channel}`)
        tell = listener
        return stop
      }
    }) as unknown as DesktopBridge
  const { unmount } = render(
    <HostLocalModels host="build-box" onSetUp={null} bridges={bridges}>
      <Heard />
    </HostLocalModels>
  )
  expect(followed).toEqual(['build-box localModels:status'])
  expect(screen.getByText('nothing')).toBeTruthy()
  act(() => tell({ looking: true } as LocalModelsState))
  expect(screen.getByText('looking true')).toBeTruthy()
  act(() => tell(null))
  expect(screen.getByText('nothing')).toBeTruthy()
  unmount()
  expect(stop).toHaveBeenCalledOnce()
})
