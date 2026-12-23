/** The longest a push service is asked to hold a message: FCM's four weeks. */
const MAX_TTL_SECONDS = 2_419_200

/** Base64url without padding. */
const BASE64URL = /^[A-Za-z0-9_-]+$/

/** One message to hand over, checked. */
export interface Push {
  /** The phone's address, opaque to the relay. It is never logged or answered. */
  address: string
  /** The sealed message, base64url. */
  message: string
  urgent: boolean
  ttl: number
}

/** What became of a message. */
export type Outcome =
  | { is: 'sent' }
  /** The address is no longer anyone's. */
  | { is: 'gone' }
  /** This address, or the account, was sent too much. */
  | { is: 'limited'; retryAfter: number }
  /** The push service asks to wait. */
  | { is: 'busy'; retryAfter: number }
  | { is: 'too-large' }
  | { is: 'failed' }

/** Hands a message to one push service. It logs nothing. */
export type Sender = (push: Push, env: Cloudflare.Env, ctx: ExecutionContext) => Promise<Outcome>

/** The request's JSON as a push and the kind of its address, or null when it is malformed. */
export function readPush(json: unknown): { kind: string; push: Push } | null {
  if (!isRecord(json) || !isRecord(json.to)) return null
  const { message, urgent, ttl } = json
  const { kind, value } = json.to
  if (typeof kind !== 'string' || typeof value !== 'string' || value === '') return null
  if (typeof message !== 'string' || !BASE64URL.test(message) || message.length % 4 === 1) return null
  if (typeof urgent !== 'boolean') return null
  if (typeof ttl !== 'number' || !Number.isInteger(ttl) || ttl < 0 || ttl > MAX_TTL_SECONDS) return null
  return { kind, push: { address: value, message, urgent, ttl } }
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}
