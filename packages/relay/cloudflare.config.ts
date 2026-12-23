import { bindings, defineConfig } from 'cf/config'

export default defineConfig({
  worker: {
    name: 'floti-push-relay',
    entrypoint: 'src/index.ts',
    compatibilityDate: '2026-12-17',

    // The one address it answers at.
    domains: ['push.floti.dev'],
    workersDev: false,
    previewUrls: false,

    // New Workers log every request unless told not to. The relay keeps nothing.
    observability: { enabled: false },

    env: {
      // The Firebase service account's JSON. A deploy without it is refused.
      FCM_SERVICE_ACCOUNT: bindings.secret(),

      // Apple's three secrets (APNS_* in src/env.d.ts) are not here: a deploy
      // without a secret named here is refused, and the relay runs without
      // them. A deploy keeps a secret it does not name.

      // For one phone's address. Approximate, and counted in each Cloudflare
      // location by itself.
      ADDRESS_LIMIT: bindings.rateLimit({
        namespace: '1001',
        simple: { limit: 60, period: 60 }
      })
    }
  }
})
