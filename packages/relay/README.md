# The push relay

Phones are notified through Google, and later Apple, with a key that cannot
ship in Floti. This Cloudflare Worker holds that key: a Floti host sends it a
sealed message and a phone's address, and it hands the message on. It cannot
open a message, and it keeps and logs nothing.

## The request

`POST https://push.floti.dev/v1/send`, JSON, at most 8 KB:

```json
{ "to": { "kind": "fcm", "value": "<address>" }, "message": "<base64url>", "urgent": true, "ttl": 86400 }
```

- `message` is base64url without padding, at most 4,095 characters.
- `urgent` sends it with high priority, which wakes the phone.
- `ttl` is how long the push service may hold it, in whole seconds, up to four weeks.

| Answer | `error` | Means |
|---|---|---|
| `202` | none, `{}` | Handed over |
| `400` | `malformed`, `unknown-kind` | Not a request it understands |
| `404`, `405` | `not-found`, `method-not-allowed` | Not `POST /v1/send` |
| `410` | `gone` | The address is no longer anyone's; forget it |
| `413` | `too-large` | The request or the message is too large |
| `429` | `rate-limited` | Too much for this address; wait `Retry-After` seconds |
| `502` | `push-service-failed` | The push service failed or could not be asked |
| `503` | `push-service-busy` | The push service asks to wait `Retry-After` seconds |

Every error is `{ "error": "<code>" }` and repeats nothing of the request. One
address gets about 60 messages a minute, counted in each Cloudflare location by
itself.

## Working on it

It is a pnpm workspace of its own. In this folder:

```bash
pnpm install
pnpm typecheck
pnpm vitest run test/relay.test.ts   # in the Workers runtime, with a stand-in for Google
pnpm build                           # the bundle a deploy would upload; uploads nothing
```

None of it needs an account. `.github/workflows/relay.yml` runs the same.

Another push service is another `Sender` (`src/push.ts`), listed by its
address's kind in `src/relay.ts`.

## Deploying

By hand, from this folder, signed in with `pnpm wrangler login` to the account
that has the `floti.dev` zone.

1. Once, and whenever the key changes: in the Firebase console, make a key for
   a service account that may send messages (Project settings, Service
   accounts). Keep its file outside the repository, give it to Cloudflare, then
   delete it:

   ```bash
   pnpm wrangler secret put FCM_SERVICE_ACCOUNT < /path/to/key.json
   ```

   In PowerShell: `Get-Content -Raw key.json | pnpm wrangler secret put FCM_SERVICE_ACCOUNT`.

2. `pnpm wrangler deploy`. It is refused while the secret is missing.
