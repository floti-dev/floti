import { act, renderHook } from '@testing-library/react'
import { expect, it } from 'vitest'
import { useChatSides } from './useChatSides'

it('knows each chat that has a side by its host and session, until the chat takes it back', () => {
  const { result } = renderHook(useChatSides)
  act(() => {
    result.current.onOffered('local', 1, true)
    result.current.onOffered('far', 2, true)
  })
  const offered = () => [['local', 1], ['far', 1], ['far', 2]].map(([host, id]) => result.current.isOffered(host as string, id as number))
  expect(offered()).toEqual([true, false, true])
  act(() => result.current.onOffered('local', 1, false))
  expect(offered()).toEqual([false, false, true])
})
