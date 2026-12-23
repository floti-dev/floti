import { type HostRuntime, RequestFailed } from '../runtime/types'

/** How much is sent at once: little enough that what the user types goes between two. */
const PIECE = 256 * 1024

type Host = Pick<HostRuntime, 'request' | 'state'>

/**
 * Sends the host a picture for a session's next message, under `uploadId`. It
 * waits while the host is away, and goes on from what the host has of it. False
 * when `signal` stopped it. Rejects with why the host does not take it.
 */
export async function upload(host: Host, session: number, uploadId: string, body: Uint8Array, signal: AbortSignal): Promise<boolean> {
  let offset = 0
  let begunAgain = false
  while (offset < body.length) {
    if (!(await isOnline(host, signal))) return false
    const before = host.state.get()
    try {
      const { receivedBytes } = await host.request('session:picture', {
        hostSessionId: session,
        uploadId,
        offset,
        totalBytes: body.length,
        body: body.subarray(offset, offset + PIECE)
      })
      if (receivedBytes === offset || receivedBytes > body.length) throw new RequestFailed('bad', null, 'no progress')
      offset = receivedBytes
    } catch (error) {
      if (signal.aborted) return false
      if (!(error instanceof RequestFailed)) throw error
      if (error.kind === 'offline') {
        // The state may not tell of it yet, or tell of the next connection already.
        await until(host, signal, () => host.state.get() !== before)
        continue
      }
      // A host that was started again has nothing of it.
      if (error.kind !== 'refused' || offset === 0 || begunAgain) throw error
      begunAgain = true
      offset = 0
    }
  }
  return !signal.aborted
}

/** Resolves once the host is there: false when `signal` says to stop first. */
export function isOnline(host: Pick<Host, 'state'>, signal: AbortSignal): Promise<boolean> {
  return until(host, signal, () => host.state.get().state === 'online')
}

function until({ state }: Pick<Host, 'state'>, signal: AbortSignal, holds: () => boolean): Promise<boolean> {
  if (signal.aborted) return Promise.resolve(false)
  if (holds()) return Promise.resolve(true)
  return new Promise((resolve) => {
    const done = (held: boolean) => {
      stop()
      signal.removeEventListener('abort', stopped)
      resolve(held)
    }
    const stopped = () => done(false)
    const stop = state.subscribe(() => {
      if (holds()) done(true)
    })
    signal.addEventListener('abort', stopped)
  })
}
