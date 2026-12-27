import { expect, it } from 'vitest'
import { FakeConnection, fakeLink } from '../../../test/host-connection'
import { createArtifactPages, createRemoteArtifactPages } from './artifact-pages'

const POLICY = { 'content-security-policy': "default-src 'none'" }

/** A host whose every file is `text`, sent at most four bytes at a time. */
function hostWith(text: string): FakeConnection {
  const connection = new FakeConnection()
  connection.answer('artifacts:files', () => ({ entry: 'index.html', headers: POLICY, files: [] }))
  connection.answer('artifacts:file', ({ path, offset }) => {
    const whole = new TextEncoder().encode(text)
    const found = path === 'index.html'
    return {
      status: found ? 200 : 404,
      contentType: 'text/html; charset=utf-8',
      totalBytes: found ? whole.length : 0,
      body: found ? whole.slice(offset ?? 0, (offset ?? 0) + 4) : new Uint8Array()
    }
  })
  return connection
}
const read = (body: Uint8Array): string => new TextDecoder().decode(body)

it('reads a file whole, with its version’s headers asked for once', async () => {
  const connection = hostWith('ten  bytes')
  const pages = createArtifactPages(fakeLink(connection))
  const file = await pages.file('ab12', 3, 'index.html')
  expect(read(file.body)).toBe('ten  bytes')
  expect(file.headers).toEqual(POLICY)
  expect((await pages.file('ab12', 3, 'gone.js')).status).toBe(404)
  expect(connection.payloads('artifacts:files')).toEqual([{ artifact: 'ab12', version: 3 }])
  await pages.file('ab12', 4, 'index.html')
  expect(connection.payloads('artifacts:files')).toHaveLength(2)
})

it('asks again for headers it could not get, and refuses a file that ends early', async () => {
  const connection = hostWith('ten  bytes')
  const pages = createArtifactPages(fakeLink(connection))
  connection.answer('artifacts:files', () => {
    throw new Error('That artifact is not here.')
  })
  await expect(pages.file('ab12', 3, 'index.html')).rejects.toThrow('not here')
  connection.answer('artifacts:files', () => ({ entry: 'index.html', headers: POLICY, files: [] }))
  expect((await pages.file('ab12', 3, 'index.html')).status).toBe(200)
  connection.answer('artifacts:file', ({ offset }) => ({
    status: 200,
    contentType: 'text/html',
    totalBytes: 10,
    body: offset === 0 ? new Uint8Array(4) : new Uint8Array()
  }))
  await expect(pages.file('ab12', 3, 'index.html')).rejects.toThrow('could not be read whole')
})

it('finds a remote host’s pages by its label while it is attached', async () => {
  const remote = createRemoteArtifactPages()
  const attached = remote.attach('build-box', fakeLink(hostWith('there')))
  expect(read((await remote.byLabel('build-box')!.file('ab12', 1, 'index.html')).body)).toBe('there')
  expect(remote.byLabel('lab')).toBeNull()
  attached.stop()
  expect(remote.byLabel('build-box')).toBeNull()
})
