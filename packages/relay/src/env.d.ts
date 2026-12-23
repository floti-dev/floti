import type * as main from './index'

declare global {
  namespace Cloudflare {
    /** What cloudflare.config.ts binds, and the secrets it cannot call optional. */
    interface Env {
      /** The Firebase service account's JSON, as Google's console gives it. */
      FCM_SERVICE_ACCOUNT: string
      /** Apple's key for push notifications, the .p8 file, and what names it and its team. */
      APNS_KEY?: string | undefined
      APNS_KEY_ID?: string | undefined
      APNS_TEAM_ID?: string | undefined
      ADDRESS_LIMIT: RateLimit
    }
    interface GlobalProps {
      mainModule: typeof main
    }
  }
}
