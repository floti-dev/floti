import { vi } from 'vitest'

export const TOKEN_URL = 'https://oauth2.googleapis.com/token'
export const SEND_URL = 'https://fcm.googleapis.com/v1/projects/test-project/messages:send'

export type Answer = () => Response | Promise<Response>

export interface Call {
  url: string
  method: string
  headers: Headers
  body: string
}

/**
 * Stands in for Google in place of `fetch`: its token service, which gives
 * `token-1`, `token-2` and so on for an hour each, and FCM, which accepts what
 * it is sent. Answers given here are used first, in order.
 */
export function standInForGoogle(answers: { tokens?: Answer[]; sends?: Answer[] } = {}) {
  const tokens = [...(answers.tokens ?? [])]
  const sends = [...(answers.sends ?? [])]
  const asked: { tokens: Call[]; sends: Call[] } = { tokens: [], sends: [] }

  vi.stubGlobal('fetch', async (input: RequestInfo, init?: RequestInit): Promise<Response> => {
    const request = new Request(input, init)
    const { url, method, headers } = request
    const call = { url, method, headers, body: await request.text() }
    if (url === TOKEN_URL) {
      const count = asked.tokens.push(call)
      return (tokens.shift() ?? (() => tokenAnswer(`token-${count}`)))()
    }
    if (url === SEND_URL) {
      asked.sends.push(call)
      return (sends.shift() ?? (() => Response.json({ name: 'projects/test-project/messages/1' })))()
    }
    throw new Error('A test reached for an address that is not Google')
  })
  return asked
}

export function tokenAnswer(token: string): Response {
  return Response.json({ access_token: token, expires_in: 3600, token_type: 'Bearer' })
}

/** An error as FCM words it, which repeats the address as the real one may. */
export function fcmError(status: number, errorCode: string, headers: Record<string, string> = {}): Response {
  return Response.json(
    {
      error: {
        code: status,
        message: 'Refused: phone-address',
        details: [{ '@type': 'type.googleapis.com/google.firebase.fcm.v1.FcmError', errorCode }]
      }
    },
    { status, headers }
  )
}
