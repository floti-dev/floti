import { signedJwt, type Signing } from './jwt'
import { isRecord, retryAfter, type Outcome, type Push, type Sender } from './push'

/** The app the messages are for. */
const TOPIC = 'dev.floti.mobile'

/** Apple's limit on a request's body, all of it. */
const MAX_BODY_BYTES = 4096

/** How long Apple has to answer. */
const SEND_TIMEOUT_MS = 10_000

/** Apple takes a token for up to an hour, and a new one at most every 20 minutes. */
const TOKEN_KEPT_MS = 50 * 60_000
const TOKEN_LEAST_MS = 20 * 60_000

/** An address as Apple gives one. It is part of a URL, so nothing else goes there. */
const HEX = /^[0-9a-f]+$/i

/**
 * What the phone shows by itself when it cannot open a message, or not in
 * time. The app's extension puts what is sealed in its place, and it runs only
 * for a message that has such words.
 */
const ALERT = { alert: { title: 'Floti', body: 'A session has news' }, sound: 'default', 'mutable-content': 1 }

/** Wakes the app and shows nothing. */
const BACKGROUND = { 'content-available': 1 }

/** Apple's words for an address that is no longer anyone's. */
const GONE = new Set(['BadDeviceToken', 'ExpiredToken', 'Unregistered'])

const ES256: Signing = {
  alg: 'ES256',
  key: { name: 'ECDSA', namedCurve: 'P-256' },
  signature: { name: 'ECDSA', hash: 'SHA-256' }
}

/** What Apple gives a developer to send with. */
interface Provider {
  /** The .p8 file: PKCS #8 in PEM. */
  key: string
  keyId: string
  teamId: string
}

/**
 * Hands messages to Apple (APNs), by the kind of a phone's address. A
 * development build's address is known to Apple's sandbox alone and any other's
 * to its production server alone, and each says of the other's that it is
 * nobody's. Both take the same token.
 */
export function createApnsSenders(): { apns: Sender; 'apns-sandbox': Sender } {
  let token: ProviderToken | undefined

  const sender =
    (server: string): Sender =>
    async (push, env) => {
      const provider = readProvider(env)
      if (provider === null) return { is: 'not-available' }
      if (!HEX.test(push.address)) return { is: 'gone' }
      const body = JSON.stringify({ aps: push.urgent ? ALERT : BACKGROUND, m: push.message })
      if (body.length > MAX_BODY_BYTES) return { is: 'too-large' }

      token ??= new ProviderToken(provider)
      const first = await token.get()
      const answer = await post(server, push, body, first)
      if (!answer.ok && answer.reason === 'ExpiredProviderToken') {
        const next = await token.after(first)
        if (next !== null) return outcomeOf(await post(server, push, body, next))
      }
      return outcomeOf(answer)
    }

  return { apns: sender('api.push.apple.com'), 'apns-sandbox': sender('api.sandbox.push.apple.com') }
}

/** The secrets, or null until all three are there. */
function readProvider(env: Cloudflare.Env): Provider | null {
  // A shell may end what it passes on with a new line.
  const [key, keyId, teamId] = [env.APNS_KEY, env.APNS_KEY_ID, env.APNS_TEAM_ID].map((secret) => secret?.trim())
  return key && keyId && teamId ? { key, keyId, teamId } : null
}

/** The token that says who sends. It is signed here, so no request waits for another's fetch. */
class ProviderToken {
  readonly #provider: Provider
  #kept: { value: Promise<string>; madeAt: number } | undefined

  constructor(provider: Provider) {
    this.#provider = provider
  }

  get(): Promise<string> {
    const now = Date.now()
    if (this.#kept === undefined || now - this.#kept.madeAt >= TOKEN_KEPT_MS) {
      this.#kept = { value: signToken(this.#provider, Math.floor(now / 1000)), madeAt: now }
    }
    return this.#kept.value
  }

  /**
   * The token after `refused`, which Apple said is too old, or null when that
   * one is too new for Apple to take another.
   */
  async after(refused: string): Promise<string | null> {
    const kept = this.#kept
    if (kept !== undefined && (await kept.value) === refused && this.#kept === kept) {
      if (Date.now() - kept.madeAt < TOKEN_LEAST_MS) return null
      this.#kept = undefined
    }
    return this.get()
  }
}

function signToken({ key, keyId, teamId }: Provider, issuedAt: number): Promise<string> {
  return signedJwt(ES256, key, { kid: keyId }, { iss: teamId, iat: issuedAt })
}

interface Answer {
  ok: boolean
  status: number
  /** Apple's word for what is wrong. */
  reason: unknown
  retryAfter: number
}

async function post(server: string, push: Push, body: string, token: string): Promise<Answer> {
  // Apple keeps one message for a phone that is off. One that is not urgent
  // only takes something back, so it is tried once and never put in the place
  // of one that says something.
  const kept = push.urgent && push.ttl > 0
  const answer = await fetch(`https://${server}/3/device/${push.address}`, {
    method: 'POST',
    headers: {
      authorization: `bearer ${token}`,
      'content-type': 'application/json',
      'apns-topic': TOPIC,
      'apns-push-type': push.urgent ? 'alert' : 'background',
      // Apple refuses a background push of priority 10.
      'apns-priority': push.urgent ? '10' : '5',
      'apns-expiration': kept ? String(Math.floor(Date.now() / 1000) + push.ttl) : '0'
    },
    body,
    // A redirect would take the address and the token elsewhere.
    redirect: 'manual',
    signal: AbortSignal.timeout(SEND_TIMEOUT_MS)
  })
  const { ok, status } = answer
  let reason: unknown
  if (ok) {
    // A body left unread holds its connection.
    await answer.body?.cancel()
  } else {
    const said: unknown = await answer.json().catch(() => undefined)
    reason = isRecord(said) ? said.reason : undefined
  }
  return { ok, status, reason, retryAfter: retryAfter(answer) }
}

function outcomeOf({ ok, status, reason, retryAfter }: Answer): Outcome {
  if (ok) return { is: 'sent' }
  // A host forgets an address that is gone, so only Apple's own word for it counts.
  if (typeof reason === 'string' && GONE.has(reason)) return { is: 'gone' }
  if (status === 413) return { is: 'too-large' }
  // This one is about the relay's token and not about the address.
  if (status === 503 || reason === 'TooManyProviderTokenUpdates') return { is: 'busy', retryAfter }
  if (status === 429) return { is: 'limited', retryAfter }
  return { is: 'failed' }
}
