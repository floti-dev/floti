import { act, renderHook } from '@testing-library/react'
import { expect, it } from 'vitest'
import { sessionRef, type SessionRecord } from '@floti/core/types'
import { useFailedCommands } from './useFailedCommands'

const command = (id: number, status = 'exited'): SessionRecord =>
  ({ id, parentId: 1, command: 'pnpm test', status, exitCode: status === 'exited' ? 1 : null }) as SessionRecord

it('has a failed command until it is opened after its end, on its own host alone', () => {
  const { result } = renderHook(useFailedCommands)
  expect(result.current.unseen('local', [command(2)])).toEqual([2])
  act(() => result.current.look(sessionRef(2)))
  expect(result.current.unseen('local', [command(2)])).toEqual([])
  expect(result.current.unseen('build', [command(2)])).toEqual([2])
})
