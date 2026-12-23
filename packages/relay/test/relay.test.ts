import { createExecutionContext, waitOnExecutionContext } from 'cloudflare:test'
import { env, exports } from 'cloudflare:workers'
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'
import { createRelay } from '../src/relay'
import { fcmError, SEND_URL, standInForGoogle, tokenAnswer } from './google'

const PUSH = {
  to: { kind: 'fcm', value: 'phone-address' },
  message: 'c2VhbGVk-_8',
  urgent: true,
  ttl: 86400
}
const NOW = Date.parse('2026-01-01T00:00:00Z')

let consoleSpies: MockInstance[]

beforeEach(() => {
  consoleSpies = (['log', 'info', 'warn', 'error', 'debug', 'trace'] as const).map((method) =>
    vi.spyOn(console, method)
  )
})

// Whatever a test sent and however it was answered, nothing was logged.
afterEach(() => {
  const logged = consoleSpies.flatMap((spy) => spy.mock.calls)
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.useRealTimers()
  expect(logged).toEqual([])
})

function sendRequest(body: BodyInit): Request<unknown, IncomingRequestCfProperties> {
  return new Request<unknown, IncomingRequestCfProperties>('https://push.floti.dev/v1/send', { method: 'POST', body })
}

/**
 * Sends to a relay of the test's own, with no token yet and a rate limit that
 * lets everything through unless it is given one.
 */
function client(limit: RateLimit['limit'] = async () => ({ success: true })) {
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
async function expectError(response: Response, status: number, error: string, headers = {}): Promise<void> {
  expect(response.status).toBe(status)
  expect(await response.json()).toEqual({ error })
  const { 'content-type': _, 'content-length': __, ...rest } = Object.fromEntries(response.headers)
  expect(rest).toEqual(headers)
}

describe('a message handed over', () => {
  it('reaches FCM as data only, high priority when urgent', async () => {
    const google = standInForGoogle()
    const response = await client()(PUSH)

    expect(response.status).toBe(202)
    expect(await response.json()).toEqual({})
    expect(google.sends).toHaveLength(1)
    const [sent] = google.sends
    expect(sent).toMatchObject({ url: SEND_URL, method: 'POST' })
    expect(sent?.headers.get('Authorization')).toBe('Bearer token-1')
    expect(JSON.parse(sent?.body ?? '')).toEqual({
      message: {
        token: 'phone-address',
        data: { m: 'c2VhbGVk-_8' },
        android: { priority: 'HIGH', ttl: '86400s' }
      }
    })
  })

  it('has normal priority when it is not urgent', async () => {
    const google = standInForGoogle()
    await client()({ ...PUSH, urgent: false, ttl: 0 })
    expect(JSON.parse(google.sends[0]?.body ?? '').message.android).toEqual({ priority: 'NORMAL', ttl: '0s' })
  })
})

describe('a request that is refused before Google is asked', () => {
  const cases: [string, unknown, number, string][] = [
    ['no JSON', 'phone-address', 400, 'malformed'],
    ['nothing', '', 400, 'malformed'],
    ['JSON that is no object', [PUSH], 400, 'malformed'],
    ['no address', { ...PUSH, to: undefined }, 400, 'malformed'],
    ['an empty address', { ...PUSH, to: { kind: 'fcm', value: '' } }, 400, 'malformed'],
    ['a kind that is no string', { ...PUSH, to: { kind: 1, value: 'phone-address' } }, 400, 'malformed'],
    ['no message', { ...PUSH, message: undefined }, 400, 'malformed'],
    ['a message that is not base64url', { ...PUSH, message: 'c2Vh+/==' }, 400, 'malformed'],
    ['a message of an impossible length', { ...PUSH, message: 'c2VhX' }, 400, 'malformed'],
    ['urgent that is no boolean', { ...PUSH, urgent: 'yes' }, 400, 'malformed'],
    ['a negative TTL', { ...PUSH, ttl: -1 }, 400, 'malformed'],
    ['a TTL of half a second', { ...PUSH, ttl: 0.5 }, 400, 'malformed'],
    ['a TTL over four weeks', { ...PUSH, ttl: 2_419_201 }, 400, 'malformed'],
    ['a kind it does not know', { ...PUSH, to: { kind: 'pigeon', value: 'phone-address' } }, 400, 'unknown-kind'],
    ['a kind every object has', { ...PUSH, to: { kind: 'toString', value: 'x' } }, 400, 'unknown-kind'],
    ['a message over what FCM carries', { ...PUSH, message: 'A'.repeat(4096) }, 413, 'too-large'],
    ['a request over 8 KB', { ...PUSH, padding: 'x'.repeat(8192) }, 413, 'too-large']
  ]

  it.each(cases)('%s', async (_, body, status, error) => {
    const google = standInForGoogle()
    await expectError(await client()(body), status, error)
    expect(google).toEqual({ tokens: [], sends: [] })
  })

  it('takes a request of exactly 8 KB and the longest message FCM carries', async () => {
    standInForGoogle()
    const push = { ...PUSH, message: 'A'.repeat(4095), padding: '' }
    push.padding = 'x'.repeat(8192 - JSON.stringify(push).length)
    expect((await client()(push)).status).toBe(202)
  })

  it('an address sent too much, counted by a hash of it', async () => {
    const google = standInForGoogle()
    const limit = vi.fn(async () => ({ success: false }))
    await expectError(await client(limit)(PUSH), 429, 'rate-limited', { 'retry-after': '60' })
    expect(limit).toHaveBeenCalledExactlyOnceWith({ key: expect.stringMatching(/^[0-9a-f]{64}$/) })
    expect(google.sends).toEqual([])
  })
})

describe("Google's answers", () => {
  const later = { 'Retry-After': '120' }
  const cases: [string, () => Response, number, string, object?][] = [
    ['a 404 with UNREGISTERED', () => fcmError(404, 'UNREGISTERED'), 410, 'gone'],
    ['UNREGISTERED under another status', () => fcmError(400, 'UNREGISTERED'), 410, 'gone'],
    ['a 404 with another code', () => fcmError(404, 'NOT_FOUND'), 502, 'push-service-failed'],
    ['a 404 that is no JSON', () => new Response('phone-address', { status: 404 }), 502, 'push-service-failed'],
    ['a refused argument', () => fcmError(400, 'INVALID_ARGUMENT'), 502, 'push-service-failed'],
    ['a 400 that is no JSON', () => new Response('phone-address', { status: 400 }), 502, 'push-service-failed'],
    ['another sender', () => fcmError(403, 'SENDER_ID_MISMATCH'), 502, 'push-service-failed'],
    ['a fault of its own', () => fcmError(500, 'INTERNAL'), 502, 'push-service-failed'],
    ['too much', () => fcmError(429, 'QUOTA_EXCEEDED', later), 429, 'rate-limited', { 'retry-after': '120' }],
    ['too much, no time named', () => fcmError(429, 'QUOTA_EXCEEDED'), 429, 'rate-limited', { 'retry-after': '60' }],
    ['a request to wait', () => fcmError(503, 'UNAVAILABLE', later), 503, 'push-service-busy', { 'retry-after': '120' }],
    [
      'a request to wait until a date',
      () => fcmError(503, 'UNAVAILABLE', { 'Retry-After': new Date(NOW + 90_000).toUTCString() }),
      503,
      'push-service-busy',
      { 'retry-after': '90' }
    ],
    [
      'a request to wait it words badly',
      () => fcmError(503, 'UNAVAILABLE', { 'Retry-After': 'phone-address' }),
      503,
      'push-service-busy',
      { 'retry-after': '60' }
    ],
    [
      'no answer',
      () => {
        throw new Error('phone-address')
      },
      502,
      'push-service-failed'
    ]
  ]

  it.each(cases)('%s', async (_, answer, status, error, headers) => {
    vi.setSystemTime(NOW)
    const google = standInForGoogle({ sends: [answer] })
    await expectError(await client()(PUSH), status, error, headers)
    expect(google.sends).toHaveLength(1)
  })
})

describe("Google's access token", () => {
  const refused = () => fcmError(401, 'UNAUTHENTICATED')
  const bearers = (google: ReturnType<typeof standInForGoogle>) =>
    google.sends.map((call) => call.headers.get('Authorization'))

  it('is kept until five minutes before it ends', async () => {
    const google = standInForGoogle()
    const send = client()
    vi.setSystemTime(NOW)
    await send(PUSH)
    vi.setSystemTime(NOW + 55 * 60_000 - 1)
    await send(PUSH)
    vi.setSystemTime(NOW + 55 * 60_000)
    await send(PUSH)
    expect(bearers(google)).toEqual(['Bearer token-1', 'Bearer token-1', 'Bearer token-2'])
    expect(google.tokens).toHaveLength(2)
  })

  it('is replaced once when Google refuses it, and the message sent again', async () => {
    const google = standInForGoogle({ sends: [refused] })
    expect((await client()(PUSH)).status).toBe(202)
    expect(bearers(google)).toEqual(['Bearer token-1', 'Bearer token-2'])
  })

  it('refused twice is a failure, with no third try', async () => {
    const google = standInForGoogle({ sends: [refused, refused] })
    await expectError(await client()(PUSH), 502, 'push-service-failed')
    expect(google.sends).toHaveLength(2)
  })

  it.each([
    ['refuses one', () => Response.json({ error: 'invalid_grant' }, { status: 400 })],
    ['answers without one', () => Response.json({})]
  ])('is asked for again by the next request when Google %s', async (_, answer) => {
    const google = standInForGoogle({ tokens: [answer] })
    const send = client()
    await expectError(await send(PUSH), 502, 'push-service-failed')
    expect((await send(PUSH)).status).toBe(202)
    expect(google.sends).toHaveLength(1)
  })

  it.each(['no JSON', '{}', '[]'])('cannot be had with a secret of %s, which no answer says', async (secret) => {
    standInForGoogle()
    await expectError(await client()(PUSH, { FCM_SERVICE_ACCOUNT: secret }), 502, 'push-service-failed')
  })
})

// The deployed Worker itself, each request in a context of its own as in
// production, where one request may wait on another's fetch.
describe('the Worker', () => {
  const push = (value: string) => JSON.stringify({ ...PUSH, to: { kind: 'fcm', value } })

  it('shares one token fetch among requests that need it at once', async () => {
    let released = false
    const google = standInForGoogle({
      tokens: [
        async () => {
          while (!released) await scheduler.wait(1)
          return tokenAnswer('shared')
        }
      ]
    })
    const digest = vi.spyOn(crypto.subtle, 'digest')
    const answers = ['a', 'b', 'c', 'd'].map((value) => exports.default.fetch(sendRequest(push(value))))
    // Each has hashed its address, the last step before it asks for a token.
    await vi.waitFor(() => expect(digest).toHaveBeenCalledTimes(4))
    await vi.waitFor(() => expect(google.tokens).toHaveLength(1))
    released = true

    expect((await Promise.all(answers)).map((answer) => answer.status)).toEqual([202, 202, 202, 202])
    expect(google.tokens).toHaveLength(1)
    expect(google.sends).toHaveLength(4)
  })

  it('limits one address to 60 a minute and leaves another alone', async () => {
    standInForGoogle()
    for (let sent = 0; sent < 60; sent++) {
      expect((await exports.default.fetch(sendRequest(push('busy')))).status).toBe(202)
    }
    await expectError(await exports.default.fetch(sendRequest(push('busy'))), 429, 'rate-limited', {
      'retry-after': '60'
    })
    expect((await exports.default.fetch(sendRequest(push('quiet')))).status).toBe(202)
  })

  it('answers at one path, by POST', async () => {
    await expectError(await exports.default.fetch('https://push.floti.dev/phone-address'), 404, 'not-found')
    await expectError(await exports.default.fetch('https://push.floti.dev/v1/send'), 405, 'method-not-allowed', {
      allow: 'POST'
    })
  })
})
