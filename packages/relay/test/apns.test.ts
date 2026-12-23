import { env, exports } from 'cloudflare:workers'
import { describe, expect, it, vi } from 'vitest'
import { apnsError, standInForApple } from './apple'
import { client, expectError, nothingIsLogged, sendRequest } from './client'
import { standInForGoogle } from './google'

const ADDRESS = '0a1B'.repeat(16)
const PUSH = { to: { kind: 'apns', value: ADDRESS }, message: 'c2VhbGVk-_8', urgent: true, ttl: 86400 }
const NOW = Date.parse('2026-01-01T00:00:00Z')
const MINUTE = 60_000

nothingIsLogged()

/** The headers the relay sets. */
const headersOf = (call?: { headers: Headers }): Record<string, string> =>
  Object.fromEntries([...(call?.headers ?? [])].filter(([name]) => name.startsWith('apns-')))

const tokensOf = (asked: { headers: Headers }[]): (string | null)[] =>
  asked.map((call) => call.headers.get('Authorization'))

describe('a message handed over', () => {
  it.each([
    ['apns', 'https://api.push.apple.com'],
    ['apns-sandbox', 'https://api.sandbox.push.apple.com']
  ])('to %s is an alert that says nothing of it', async (kind, server) => {
    vi.setSystemTime(NOW)
    const apple = standInForApple()
    const response = await client()({ ...PUSH, to: { kind, value: ADDRESS } })

    expect(response.status).toBe(202)
    expect(await response.json()).toEqual({})
    expect(apple).toHaveLength(1)
    const [sent] = apple
    expect(sent).toMatchObject({ url: `${server}/3/device/${ADDRESS}`, method: 'POST', redirect: 'manual' })
    expect(headersOf(sent)).toEqual({
      'apns-topic': 'dev.floti.mobile',
      'apns-push-type': 'alert',
      'apns-priority': '10',
      'apns-expiration': String(NOW / 1000 + 86400)
    })
    expect(JSON.parse(sent?.body ?? '')).toEqual({
      aps: { alert: { title: 'Floti', body: 'A session has news' }, sound: 'default', 'mutable-content': 1 },
      m: 'c2VhbGVk-_8'
    })
  })

  it('that is not urgent wakes the app in the background, once', async () => {
    const apple = standInForApple()
    await client()({ ...PUSH, urgent: false })
    expect(headersOf(apple[0])).toEqual({
      'apns-topic': 'dev.floti.mobile',
      'apns-push-type': 'background',
      'apns-priority': '5',
      'apns-expiration': '0'
    })
    expect(JSON.parse(apple[0]?.body ?? '')).toEqual({ aps: { 'content-available': 1 }, m: 'c2VhbGVk-_8' })
  })

  it('with no time to live is tried once', async () => {
    const apple = standInForApple()
    await client()({ ...PUSH, ttl: 0 })
    expect(headersOf(apple[0])).toMatchObject({ 'apns-push-type': 'alert', 'apns-expiration': '0' })
  })

  it('fits what Apple takes at its longest, and one that does not is not sent', async () => {
    const apple = standInForApple()
    // `PUSH_MESSAGE_BYTES` and the seal's 48 in floti-protocol, as base64url.
    const longest = Math.ceil(((2900 + 48) * 4) / 3)
    expect((await client()({ ...PUSH, message: 'A'.repeat(longest) })).status).toBe(202)
    expect(new TextEncoder().encode(apple[0]?.body).length).toBeLessThanOrEqual(4096)

    await expectError(await client()({ ...PUSH, message: 'A'.repeat(4095) }), 413, 'too-large')
    expect(apple).toHaveLength(1)
  })
})

describe('what is answered without asking Apple', () => {
  it.each(['APNS_KEY', 'APNS_KEY_ID', 'APNS_TEAM_ID'])('any address of its while %s is missing', async (secret) => {
    const apple = standInForApple()
    for (const kind of ['apns', 'apns-sandbox']) {
      const push = { ...PUSH, to: { kind, value: ADDRESS } }
      await expectError(await client()(push, { [secret]: undefined }), 400, 'kind-not-available')
    }
    expect(apple).toEqual([])
  })

  it('nothing of Google’s is held up by that', async () => {
    const google = standInForGoogle()
    const none = { APNS_KEY: undefined, APNS_KEY_ID: undefined, APNS_TEAM_ID: undefined }
    expect((await client()({ ...PUSH, to: { kind: 'fcm', value: 'phone-address' } }, none)).status).toBe(202)
    expect(google.sends).toHaveLength(1)
  })

  it.each(['phone-address', '../../elsewhere', `${ADDRESS}?x`])('an address of no phone: %s', async (value) => {
    const apple = standInForApple()
    await expectError(await client()({ ...PUSH, to: { kind: 'apns', value } }), 410, 'gone')
    expect(apple).toEqual([])
  })
})

describe("Apple's answers", () => {
  const wait = { 'retry-after': '60' }
  const failed: [number, string] = [502, 'push-service-failed']
  const cases: [string, () => Response, number, string, object?][] = [
    ['410 Unregistered', () => apnsError(410, 'Unregistered'), 410, 'gone'],
    ['410 ExpiredToken', () => apnsError(410, 'ExpiredToken'), 410, 'gone'],
    ['400 BadDeviceToken', () => apnsError(400, 'BadDeviceToken'), 410, 'gone'],
    ['410 with no word', () => new Response(ADDRESS, { status: 410 }), ...failed],
    ['400 DeviceTokenNotForTopic', () => apnsError(400, 'DeviceTokenNotForTopic'), ...failed],
    ['403 InvalidProviderToken', () => apnsError(403, 'InvalidProviderToken'), ...failed],
    ['404 BadPath', () => apnsError(404, 'BadPath'), ...failed],
    ['413 PayloadTooLarge', () => apnsError(413, 'PayloadTooLarge'), 413, 'too-large'],
    ['429 TooManyRequests', () => apnsError(429, 'TooManyRequests'), 429, 'rate-limited', wait],
    [
      '429 TooManyProviderTokenUpdates',
      () => apnsError(429, 'TooManyProviderTokenUpdates'),
      503,
      'push-service-busy',
      wait
    ],
    ['500 InternalServerError', () => apnsError(500, 'InternalServerError'), ...failed],
    ['503 ServiceUnavailable', () => apnsError(503, 'ServiceUnavailable'), 503, 'push-service-busy', wait],
    [
      '503 Shutdown with a time',
      () => apnsError(503, 'Shutdown', { 'Retry-After': '900' }),
      503,
      'push-service-busy',
      { 'retry-after': '900' }
    ],
    ['a redirect', () => new Response(null, { status: 307, headers: { Location: 'https://x.example' } }), ...failed],
    [
      'none',
      () => {
        throw new Error(ADDRESS)
      },
      ...failed
    ]
  ]

  it.each(cases)('%s', async (_, answer, status, error, headers) => {
    const apple = standInForApple(answer)
    await expectError(await client()(PUSH), status, error, headers)
    expect(apple).toHaveLength(1)
  })
})

describe('the token that says who sends', () => {
  const expired = () => apnsError(403, 'ExpiredProviderToken')
  const fromBase64url = (text: string): Uint8Array =>
    Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (char) => char.charCodeAt(0))

  it('is signed with the key and names it and its team', async () => {
    vi.setSystemTime(NOW)
    const apple = standInForApple()
    // As a shell passes on what was typed.
    await client()(PUSH, { APNS_KEY_ID: 'TESTKEY123\r\n', APNS_TEAM_ID: 'TESTTEAM12\n' })
    const [scheme, jwt = ''] = tokensOf(apple)[0]?.split(' ') ?? []
    expect(scheme).toBe('bearer')

    const [header = '', claims = '', signature = ''] = jwt.split('.')
    const curve = { name: 'ECDSA', namedCurve: 'P-256' }
    const key = await crypto.subtle.importKey('spki', fromBase64url(env.TEST_APNS_PUBLIC_KEY), curve, false, ['verify'])
    const signed = new TextEncoder().encode(`${header}.${claims}`)
    const algorithm = { name: 'ECDSA', hash: 'SHA-256' }
    expect(await crypto.subtle.verify(algorithm, key, fromBase64url(signature), signed)).toBe(true)
    const read = (part: string): unknown => JSON.parse(new TextDecoder().decode(fromBase64url(part)))
    expect(read(header)).toEqual({ alg: 'ES256', kid: 'TESTKEY123' })
    expect(read(claims)).toEqual({ iss: 'TESTTEAM12', iat: NOW / 1000 })
  })

  it('is kept for 50 minutes, for both servers', async () => {
    const apple = standInForApple()
    const send = client()
    vi.setSystemTime(NOW)
    await send(PUSH)
    await send({ ...PUSH, to: { kind: 'apns-sandbox', value: ADDRESS } })
    vi.setSystemTime(NOW + 50 * MINUTE - 1)
    await send(PUSH)
    vi.setSystemTime(NOW + 50 * MINUTE)
    await send(PUSH)
    const [first, second, third, fourth] = tokensOf(apple)
    expect([second, third]).toEqual([first, first])
    expect(fourth).not.toBe(first)
  })

  it('is replaced once when Apple calls it too old, and the message sent again', async () => {
    const apple = standInForApple(() => new Response(null), expired, expired)
    const send = client()
    vi.setSystemTime(NOW)
    await send(PUSH)
    vi.setSystemTime(NOW + 20 * MINUTE)
    await expectError(await send(PUSH), 502, 'push-service-failed')
    expect((await send(PUSH)).status).toBe(202)
    const [first, refused, next, last] = tokensOf(apple)
    expect(refused).toBe(first)
    expect(next).not.toBe(first)
    expect(last).toBe(next)
    expect(apple).toHaveLength(4)
  })

  it('is not replaced within 20 minutes, as Apple would take no other', async () => {
    const apple = standInForApple(expired)
    await expectError(await client()(PUSH), 502, 'push-service-failed')
    expect(apple).toHaveLength(1)
  })

  it('cannot be had from a key that is none, which no answer says', async () => {
    const apple = standInForApple()
    await expectError(await client()(PUSH, { APNS_KEY: 'phone-address' }), 502, 'push-service-failed')
    expect(apple).toEqual([])
  })

  // The deployed Worker itself, each request in a context of its own.
  it('is one for requests that need it at once', async () => {
    const apple = standInForApple()
    const push = (value: string) => sendRequest(JSON.stringify({ ...PUSH, to: { kind: 'apns', value } }))
    const answers = await Promise.all(['aa', 'bb', 'cc', 'dd'].map((value) => exports.default.fetch(push(value))))
    expect(answers.map((answer) => answer.status)).toEqual([202, 202, 202, 202])
    expect(new Set(tokensOf(apple)).size).toBe(1)
  })
})
