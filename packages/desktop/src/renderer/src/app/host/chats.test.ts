import { RequestFailed, type ChannelListener } from '@floti/core/chat'
import { expect, it, vi } from 'vitest'
import { FakeConnection, fakeReach, reconnectingReach } from '../../../../../test/fake-connection'
import { HostConnectionEnded, HostRequestError } from '../../../../shared/host/client'
import { createChatsAdapter } from './chats'

const QUEUED = { id: 1, text: 'go on', at: 1, state: 'queued', waitsFor: 'working' } as const

const listening = () => ({ snapshot: vi.fn(), event: vi.fn(), refused: vi.fn() }) satisfies ChannelListener<'session:messages'>

it('asks the host what a chat asks, in the host’s own shapes', async () => {
  const connection = new FakeConnection().answer('session:enqueue', () => ({ messageId: 1 }))
  const { requests } = createChatsAdapter(fakeReach(connection))
  const ask = { hostSessionId: 7, text: 'Sort by day.', pictures: ['p1'] }
  expect(await requests?.['session:enqueue']?.(ask)).toEqual({ messageId: 1 })
  expect(connection.payloads('session:enqueue')).toEqual([ask])
  connection.answer('session:enqueue', () => {
    throw new Error('This host does not know that session.')
  })
  await expect(requests?.['session:enqueue']?.({ hostSessionId: 8, text: 'x' })).rejects.toThrow('does not know that session')
})

it('follows one session, on the next connection too, until it is told to stop', async () => {
  const first = new FakeConnection()
  const reach = reconnectingReach(first)
  const listener = listening()
  const following = createChatsAdapter(reach).follow('session:messages', 7, listener)
  await reach.connection()
  expect(first.keys.get('session:messages')).toEqual({ hostSessionId: 7 })
  first.snapshot('session:messages', [])
  first.push('session:messages', [QUEUED])
  first.subscriptions.get('session:messages')?.error?.(new HostConnectionEnded('The host stopped.'))

  const next = new FakeConnection()
  await reach.reconnect(next)
  next.snapshot('session:messages', [QUEUED])
  expect(listener.snapshot.mock.calls).toEqual([[[]], [[QUEUED]]])
  expect(listener.event.mock.calls).toEqual([[[QUEUED]]])
  expect(listener.refused).not.toHaveBeenCalled()

  following.unsubscribe()
  expect(next.subscriptions.has('session:messages')).toBe(false)
  const last = new FakeConnection()
  await reach.reconnect(last)
  expect(last.subscriptions.has('session:messages')).toBe(false)
})

it('says once that a host does not serve it, and asks it no more', async () => {
  const first = new FakeConnection()
  const reach = reconnectingReach(first)
  const listener = listening()
  createChatsAdapter(reach).follow('session:messages', 7, listener)
  await reach.connection()
  first.subscriptions.get('session:messages')?.error?.(new Error('This host has no such channel.'))
  expect(listener.refused).toHaveBeenCalledWith('This host has no such channel.')
  const next = new FakeConnection()
  await reach.reconnect(next)
  expect(next.subscriptions.has('session:messages')).toBe(false)
})

it('tells a chat whether its host is there, and what a refusal is from what was not sent', async () => {
  const connection = new FakeConnection().answer('session:interrupt', () => {
    throw new HostRequestError('session:interrupt', 'failed', 'It has no key for that.')
  })
  const reach = reconnectingReach(connection)
  const chats = createChatsAdapter(reach)
  const failure = () => chats.ask('session:interrupt', { hostSessionId: 7 }).catch((error: unknown) => error)
  expect(chats.state.get()).toEqual({ state: 'connecting' })
  expect(await failure()).toMatchObject({ name: 'RequestFailed', kind: 'offline' })

  await reach.connection()
  expect(chats.state.get()).toEqual({ state: 'online', welcome: connection.welcome })
  expect(await failure()).toEqual(new RequestFailed('refused', 'failed', 'It has no key for that.'))
})
