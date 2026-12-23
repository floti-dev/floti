declare namespace Cloudflare {
  interface Env {
    /** The public half of the service account's key: SPKI, base64. */
    TEST_PUBLIC_KEY: string
    /** The public half of Apple's key: SPKI, base64. */
    TEST_APNS_PUBLIC_KEY: string
  }
}
