import { createExecutionContext, waitOnExecutionContext } from 'cloudflare:test'
import { env } from 'cloudflare:workers'
import { afterEach, beforeEach, expect, vi, type MockInstance } from 'vitest'
import { createRelay } from '../src/relay'

/** Whatever a test sent and however it was answered, nothing was logged. It also undoes what the test replaced. */
export function nothingIsLogged(): void {
  let consoleSpies: MockInstance[]

  beforeEach(() => {
    consoleSpies = (['log', 'info', 'warn', 'error', 'debug', 'trace'] as const).map((method) =>
      vi.spyOn(console, method)
    )
  })

  afterEach(() => {
    const logged = consoleSpies.flatMap((spy) => spy.mock.calls)
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
    vi.useRealTimers()
    expect(logged).toEqual([])
  })
}

export function sendRequest(body: BodyInit): Request<unknown, IncomingRequestCfProperties> {
  return new Request<unknown, IncomingRequestCfProperties>('https://push.floti.dev/v1/send', { method: 'POST', body })
}

/**
 * Sends to a relay of the test's own, with no token yet and a rate limit that
 * lets everything through unless it is given one.
 */
export function client(limit: RateLimit['limit'] = async () => ({ success: true })) {
  const relay = createRelay()
  return async (body: unknown, bindings: Partial<Cloudflare.Env> = {}): Promise<Response> => {
    const ctx = createExecutionContext()
    const request = sendRequest(typeof body === 'string' ? body : JSON.stringify(body))
    const response = await relay.fetch(request, { ...env, ADDRESS_LIMIT: { limit }, ...bindings }, ctx)
    await waitOnExecutionContext(ctx)
    return response
  }
}

/** The answer is this status and code and holds nothing else, its headers included. */
export async function expectError(response: Response, status: number, error: string, headers = {}): Promise<void> {
  expect(response.status).toBe(status)
  expect(await response.json()).toEqual({ error })
  const { 'content-type': _, 'content-length': __, ...rest } = Object.fromEntries(response.headers)
  expect(rest).toEqual(headers)
}
