import type * as main from './index'

declare global {
  namespace Cloudflare {
    /** What cloudflare.config.ts binds. */
    interface Env {
      /** The Firebase service account's JSON, as Google's console gives it. */
      FCM_SERVICE_ACCOUNT: string
      ADDRESS_LIMIT: RateLimit
    }
    interface GlobalProps {
      mainModule: typeof main
    }
  }
}
