import { isRecord } from './push'

const TOKEN_URL = 'https://oauth2.googleapis.com/token'
const SCOPE = 'https://www.googleapis.com/auth/firebase.messaging'

/** The longest life Google allows the signed request for a token. */
const JWT_LIFETIME_SECONDS = 3600

/** A token is replaced this long before it ends, so none ends on its way. */
const RENEW_BEFORE_MS = 5 * 60_000

/** How long Google has to answer with a token. */
const FETCH_TIMEOUT_MS = 10_000

/** How long a request waits for a token another request is fetching. */
const WAIT_TIMEOUT_MS = 15_000

/** What the relay uses of a service account's JSON. */
export interface ServiceAccount {
  projectId: string
  clientEmail: string
  /** PKCS #8 in PEM. */
  privateKey: string
  keyId: string
}

export function readServiceAccount(json: string): ServiceAccount {
  const account: unknown = JSON.parse(json)
  if (!isRecord(account)) throw new Error('The service account is not an object')
  const field = (name: string): string => {
    const value = account[name]
    if (typeof value !== 'string' || value === '') throw new Error(`The service account has no ${name}`)
    return value
  }
  return {
    projectId: field('project_id'),
    clientEmail: field('client_email'),
    privateKey: field('private_key'),
    keyId: field('private_key_id')
  }
}

/**
 * The service account's access token, fetched when it is first needed and kept
 * until shortly before it ends. Requests that need one at the same time share
 * one fetch.
 */
export class AccessToken {
  readonly #account: ServiceAccount
  #kept: { value: string; renewAt: number } | undefined
  #fetching: Promise<string> | undefined

  constructor(account: ServiceAccount) {
    this.#account = account
  }

  async get(ctx: ExecutionContext): Promise<string> {
    if (this.#kept !== undefined && Date.now() < this.#kept.renewAt) return this.#kept.value

    if (this.#fetching === undefined) {
      this.#fetching = this.#fetch()
      // Other requests may be waiting on this fetch, so it outlives the request
      // that began it, whose caller may hang up.
      ctx.waitUntil(this.#fetching.catch(() => undefined))
    }
    const fetching = this.#fetching
    try {
      // The runtime ends a request that waits on nothing of its own. The
      // deadline's timer is the request's own, and it also covers a fetch that
      // ended with its request and will never settle.
      return await within(fetching, WAIT_TIMEOUT_MS)
    } finally {
      if (this.#fetching === fetching) this.#fetching = undefined
    }
  }

  /** Drops a token Google refused, unless another request has replaced it already. */
  forget(refused: string): void {
    if (this.#kept?.value === refused) this.#kept = undefined
  }

  async #fetch(): Promise<string> {
    const askedAt = Date.now()
    const answer = await fetch(TOKEN_URL, {
      method: 'POST',
      body: new URLSearchParams({
        grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer',
        assertion: await signJwt(this.#account, Math.floor(askedAt / 1000))
      }),
      signal: AbortSignal.timeout(FETCH_TIMEOUT_MS)
    })
    if (!answer.ok) {
      await answer.body?.cancel()
      throw new Error('Google gave no access token')
    }
    const body: unknown = await answer.json()
    if (!isRecord(body) || typeof body.access_token !== 'string' || typeof body.expires_in !== 'number') {
      throw new Error('Google answered without an access token')
    }
    this.#kept = { value: body.access_token, renewAt: askedAt + body.expires_in * 1000 - RENEW_BEFORE_MS }
    return body.access_token
  }
}

/** The JWT that asks Google for a token, signed with the account's key (RS256). */
export async function signJwt(account: ServiceAccount, issuedAt: number): Promise<string> {
  const key = await crypto.subtle.importKey(
    'pkcs8',
    pemBytes(account.privateKey),
    { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' },
    false,
    ['sign']
  )
  const encoder = new TextEncoder()
  const part = (value: object): string => base64url(encoder.encode(JSON.stringify(value)))
  const header = part({ alg: 'RS256', typ: 'JWT', kid: account.keyId })
  const claims = part({
    iss: account.clientEmail,
    scope: SCOPE,
    aud: TOKEN_URL,
    iat: issuedAt,
    exp: issuedAt + JWT_LIFETIME_SECONDS
  })
  const signature = await crypto.subtle.sign('RSASSA-PKCS1-v1_5', key, encoder.encode(`${header}.${claims}`))
  return `${header}.${claims}.${base64url(new Uint8Array(signature))}`
}

function pemBytes(pem: string): Uint8Array {
  const base64 = pem.replace(/-----[A-Z ]+-----/g, '').replace(/\s+/g, '')
  return Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
}

function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '')
}

/** The promise's answer, or a rejection once the time is up. */
async function within<T>(promise: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | null = null
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error('Timed out')), ms)
  })
  try {
    return await Promise.race([promise, deadline])
  } finally {
    clearTimeout(timer)
  }
}
