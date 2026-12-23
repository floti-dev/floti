import { vi } from 'vitest'
import type { Answer, Call } from './google'

/** Stands in for both of Apple's servers in place of `fetch`. It accepts what it is sent, after the answers given here. */
export function standInForApple(...answers: Answer[]): (Call & { redirect: string })[] {
  const asked: (Call & { redirect: string })[] = []
  vi.stubGlobal('fetch', async (input: RequestInfo, init?: RequestInit): Promise<Response> => {
    const request = new Request(input, init)
    const { url, method, headers, redirect } = request
    if (!/^https:\/\/api\.(sandbox\.)?push\.apple\.com\//.test(url)) {
      throw new Error('A test reached for an address that is not Apple')
    }
    asked.push({ url, method, headers, redirect, body: await request.text() })
    return (answers.shift() ?? (() => new Response(null, { status: 200 })))()
  })
  return asked
}

/** An error as Apple words it. */
export function apnsError(status: number, reason: string, headers: Record<string, string> = {}): Response {
  return Response.json({ reason }, { status, headers })
}
