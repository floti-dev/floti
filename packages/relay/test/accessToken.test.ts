import { env } from 'cloudflare:workers'
import { expect, it } from 'vitest'
import { readServiceAccount, signJwt } from '../src/accessToken'
import { TOKEN_URL } from './google'

const fromBase64url = (text: string): Uint8Array =>
  Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (char) => char.charCodeAt(0))

it("signs Google's JWT so that it checks out against the account's public key", async () => {
  const jwt = await signJwt(readServiceAccount(env.FCM_SERVICE_ACCOUNT), 1_700_000_000)
  const [header = '', claims = '', signature = ''] = jwt.split('.')
  const algorithm = { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }
  const key = await crypto.subtle.importKey('spki', fromBase64url(env.TEST_PUBLIC_KEY), algorithm, false, ['verify'])
  const signed = new TextEncoder().encode(`${header}.${claims}`)

  expect(await crypto.subtle.verify(algorithm, key, fromBase64url(signature), signed)).toBe(true)
  const read = (part: string): unknown => JSON.parse(new TextDecoder().decode(fromBase64url(part)))
  expect(read(header)).toEqual({ alg: 'RS256', typ: 'JWT', kid: 'test-key-id' })
  expect(read(claims)).toEqual({
    iss: 'relay@test-project.example.com',
    scope: 'https://www.googleapis.com/auth/firebase.messaging',
    aud: TOKEN_URL,
    iat: 1_700_000_000,
    exp: 1_700_003_600
  })
})
