import { createApnsSenders } from './apns'
import { createFcmSender } from './fcm'
import { readPush, type Outcome, type Push, type Sender } from './push'

/** The largest request read, in bytes. */
const MAX_REQUEST_BYTES = 8 * 1024

/** The rate limit's period in cloudflare.config.ts: after it, an address starts anew. */
const LIMIT_PERIOD_SECONDS = 60

type ErrorCode =
  | 'not-found'
  | 'method-not-allowed'
  | 'malformed'
  | 'unknown-kind'
  | 'kind-not-available'
  | 'too-large'
  | 'gone'
  | 'rate-limited'
  | 'push-service-busy'
  | 'push-service-failed'

/**
 * The relay. It hands a sealed message to the push service its address names
 * and keeps nothing: it never logs, and an error answer is a code that repeats
 * nothing of the request.
 */
export function createRelay() {
  // By an address's kind. Another push service is one more line here.
  const senders: Record<string, Sender> = {
    fcm: createFcmSender(),
    ...createApnsSenders()
  }

  return {
    async fetch(request, env, ctx): Promise<Response> {
      try {
        return await answer(request, env, ctx, senders)
      } catch {
        // An error left to the runtime would be recorded with what it says.
        return refuse(502, 'push-service-failed')
      }
    }
  } satisfies ExportedHandler<Cloudflare.Env>
}

async function answer(
  request: Request,
  env: Cloudflare.Env,
  ctx: ExecutionContext,
  senders: Record<string, Sender>
): Promise<Response> {
  if (new URL(request.url).pathname !== '/v1/send') return refuse(404, 'not-found')
  if (request.method !== 'POST') return refuse(405, 'method-not-allowed', { Allow: 'POST' })

  const body = await readBody(request)
  if (body === null) return refuse(413, 'too-large')
  const read = readPush(parseJson(body))
  if (read === null) return refuse(400, 'malformed')
  const { kind, push } = read
  const send = Object.hasOwn(senders, kind) ? senders[kind] : undefined
  if (send === undefined) return refuse(400, 'unknown-kind')

  const { success } = await env.ADDRESS_LIMIT.limit({ key: await limitKey(kind, push) })
  if (!success) return outcomeAnswer({ is: 'limited', retryAfter: LIMIT_PERIOD_SECONDS })

  return outcomeAnswer(await send(push, env, ctx))
}

function outcomeAnswer(outcome: Outcome): Response {
  switch (outcome.is) {
    case 'sent':
      return Response.json({}, { status: 202 })
    case 'gone':
      return refuse(410, 'gone')
    case 'too-large':
      return refuse(413, 'too-large')
    case 'not-available':
      return refuse(400, 'kind-not-available')
    case 'limited':
      return refuse(429, 'rate-limited', { 'Retry-After': String(outcome.retryAfter) })
    case 'busy':
      return refuse(503, 'push-service-busy', { 'Retry-After': String(outcome.retryAfter) })
    case 'failed':
      return refuse(502, 'push-service-failed')
  }
}

function refuse(status: number, error: ErrorCode, headers: Record<string, string> = {}): Response {
  return Response.json({ error }, { status, headers })
}

/** The request's body, or null when it is over the limit, of which no more is read. */
async function readBody(request: Request): Promise<Uint8Array | null> {
  const bytes = new Uint8Array(MAX_REQUEST_BYTES)
  let length = 0
  for await (const chunk of request.body ?? []) {
    if (length + chunk.byteLength > MAX_REQUEST_BYTES) return null
    bytes.set(chunk, length)
    length += chunk.byteLength
  }
  return bytes.subarray(0, length)
}

/** The JSON in UTF-8 bytes, or undefined when it is not that. */
function parseJson(bytes: Uint8Array): unknown {
  try {
    return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes))
  } catch {
    return undefined
  }
}

/** What an address is counted by, so the address itself goes nowhere but its push service. */
async function limitKey(kind: string, push: Push): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${kind}:${push.address}`))
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('')
}
