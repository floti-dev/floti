import { generateKeyPairSync } from 'node:crypto'
import { cloudflareTest } from '@cloudflare/vitest-plugin'
import { defineConfig } from 'vitest/config'

// A service account made for this run, so no key is in the repository.
const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
const account = {
  type: 'service_account',
  project_id: 'test-project',
  private_key_id: 'test-key-id',
  private_key: privateKey.export({ type: 'pkcs8', format: 'pem' }),
  client_email: 'relay@test-project.example.com'
}

// A key as Apple gives one, made for this run as well.
const apple = generateKeyPairSync('ec', { namedCurve: 'P-256' })

// The Worker runs in the Workers runtime with its own cloudflare.config.ts. A
// test stands in for Google and Apple by replacing `fetch` (test/google.ts,
// test/apple.ts); a request that gets past that is refused here and never
// reaches the network. The bindings below take the place of the secrets.
export default defineConfig({
  plugins: [
    cloudflareTest({
      config: './cloudflare.config.ts',
      miniflare: {
        bindings: {
          FCM_SERVICE_ACCOUNT: JSON.stringify(account),
          TEST_PUBLIC_KEY: publicKey.export({ type: 'spki', format: 'der' }).toString('base64'),
          APNS_KEY: apple.privateKey.export({ type: 'pkcs8', format: 'pem' }),
          APNS_KEY_ID: 'TESTKEY123',
          APNS_TEAM_ID: 'TESTTEAM12',
          TEST_APNS_PUBLIC_KEY: apple.publicKey.export({ type: 'spki', format: 'der' }).toString('base64')
        },
        outboundService: () => {
          throw new Error('A test reached for the network')
        }
      }
    })
  ],
  test: { include: ['test/**/*.test.ts'] }
})
