import { AccessToken, readServiceAccount, type ServiceAccount } from './accessToken'
import { isRecord, type Outcome, type Push, type Sender } from './push'

/** FCM's limit on a message's data, its keys counted. */
const MAX_DATA_BYTES = 4096

/** The key the sealed message is under. */
const DATA_KEY = 'm'

/** How long FCM has to answer. */
const SEND_TIMEOUT_MS = 10_000

/** The wait when Google names none: the least it asks for after a 429. */
const DEFAULT_RETRY_SECONDS = 60

/** Hands messages to Google (FCM HTTP v1) as the service account in the secret. */
export function createFcmSender(): Sender {
  let google: { account: ServiceAccount; token: AccessToken } | undefined

  return async (push, env, ctx) => {
    if (DATA_KEY.length + push.message.length > MAX_DATA_BYTES) return { is: 'too-large' }

    if (google === undefined) {
      const account = readServiceAccount(env.FCM_SERVICE_ACCOUNT)
      google = { account, token: new AccessToken(account) }
    }
    const { account, token } = google

    const first = await token.get(ctx)
    const answer = await post(push, account, first)
    if (answer.status !== 401) return outcomeOf(answer)

    // Google ended the token before its time: one more try, with a new one.
    await answer.body?.cancel()
    token.forget(first)
    return outcomeOf(await post(push, account, await token.get(ctx)))
  }
}

function post(push: Push, account: ServiceAccount, token: string): Promise<Response> {
  return fetch(`https://fcm.googleapis.com/v1/projects/${account.projectId}/messages:send`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({
      message: {
        // Google takes a registration token or an installation id here.
        token: push.address,
        data: { [DATA_KEY]: push.message },
        android: { priority: push.urgent ? 'HIGH' : 'NORMAL', ttl: `${push.ttl}s` }
      }
    }),
    signal: AbortSignal.timeout(SEND_TIMEOUT_MS)
  })
}

async function outcomeOf(answer: Response): Promise<Outcome> {
  if (answer.ok) {
    // A body left unread holds its connection.
    await answer.body?.cancel()
    return { is: 'sent' }
  }
  // A host forgets an address that is gone, so only FCM's own word for it
  // counts: a 404 alone may be a wrong project or a path that moved.
  if (await saysUnregistered(answer)) return { is: 'gone' }
  if (answer.status === 429) return { is: 'limited', retryAfter: retryAfter(answer) }
  if (answer.status === 503) return { is: 'busy', retryAfter: retryAfter(answer) }
  return { is: 'failed' }
}

/** Whether FCM's error carries the code `UNREGISTERED`. */
async function saysUnregistered(answer: Response): Promise<boolean> {
  const body: unknown = await answer.json().catch(() => undefined)
  if (!isRecord(body) || !isRecord(body.error) || !Array.isArray(body.error.details)) return false
  return body.error.details.some((detail) => isRecord(detail) && detail.errorCode === 'UNREGISTERED')
}

/** Google's `Retry-After`, seconds or a date, in whole seconds. */
function retryAfter(answer: Response): number {
  const value = answer.headers.get('Retry-After') ?? ''
  if (/^\d{1,9}$/.test(value)) return Number(value)
  const seconds = Math.ceil((Date.parse(value) - Date.now()) / 1000)
  return seconds > 0 ? seconds : DEFAULT_RETRY_SECONDS
}
