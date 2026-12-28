import type { KeptArtifact } from '@floti/core/types'
import { expect, it } from 'vitest'
import { FakeConnection, fakeReach } from '../../../../../test/fake-connection'
import { createArtifactsAdapter } from './artifacts'

const PAGE: KeptArtifact = {
  id: '3f9a0c21be',
  title: 'Which way to sync',
  summary: '',
  kind: 'markdown',
  version: 2,
  session: 3,
  sessionTitle: null,
  backend: 'codex',
  createdAt: '2026-12-26T10:00:00.000Z',
  updatedAt: '2026-12-26T11:00:00.000Z',
  picture: false
}

it('tells a host’s artifacts as they change, answers what is asked of one, and says nothing once the host stops saying', async () => {
  const picture = { contentType: 'image/png', body: new Uint8Array([1]) }
  const connection = new FakeConnection()
    .answer('artifacts:versions', () => ({ versions: [] }))
    .answer('artifacts:picture', () => ({ picture }))
    .answer('artifacts:delete', () => null)
    .answer('artifacts:restore', () => null)
    .answer('artifacts:share', () => null)
  const adapter = createArtifactsAdapter(fakeReach(connection, 'No host.'))
  const told: (readonly KeptArtifact[] | null)[] = []
  adapter.events?.['artifacts:list']?.((list) => told.push(list))
  await Promise.resolve()

  connection.snapshot('artifacts:list', { artifacts: [] })
  connection.push('artifacts:list', { artifacts: [PAGE] })
  expect(told).toEqual([[], [PAGE]])

  expect(await adapter.requests?.['artifacts:versions']?.({ artifact: PAGE.id })).toEqual([])
  expect(await adapter.requests?.['artifacts:picture']?.({ artifact: PAGE.id, version: 2 })).toEqual(picture)
  await adapter.requests?.['artifacts:delete']?.({ artifact: PAGE.id })
  expect(connection.payloads('artifacts:delete')).toEqual([{ artifact: PAGE.id }])
  await adapter.requests?.['artifacts:restore']?.({ artifact: PAGE.id })
  expect(connection.payloads('artifacts:restore')).toEqual([{ artifact: PAGE.id }])
  const share = { artifact: PAGE.id, share: true, public: true }
  await adapter.requests?.['artifacts:share']?.(share)
  expect(connection.payloads('artifacts:share')).toEqual([share])

  connection.subscriptions.get('artifacts:list')?.error?.(new Error('the host restarted'))
  expect(told.at(-1)).toBeNull()
})
