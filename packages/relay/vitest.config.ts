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

// The Worker runs in the Workers runtime with its own wrangler.jsonc. A test
// stands in for Google by replacing `fetch` (test/google.ts); a request that
// gets past that is refused here and never reaches the network. The run warns
// that the required secret is missing: it looks for a real one, and the
// binding below takes its place.
export default defineConfig({
  plugins: [
    cloudflareTest({
      wrangler: { configPath: './wrangler.jsonc' },
      miniflare: {
        bindings: {
          FCM_SERVICE_ACCOUNT: JSON.stringify(account),
          TEST_PUBLIC_KEY: publicKey.export({ type: 'spki', format: 'der' }).toString('base64')
        },
        outboundService: () => {
          throw new Error('A test reached for the network')
        }
      }
    })
  ],
  test: { include: ['test/**/*.test.ts'] }
})
