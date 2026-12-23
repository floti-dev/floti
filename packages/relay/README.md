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

The key is a service account's that may send messages: in the Firebase console,
Project settings, Service accounts, make one and keep its file outside the
repository. Delete the files below once they are used.

- **The first deploy** brings the key along, because `wrangler.jsonc` requires
  it and Wrangler refuses to make the Worker without it. Wrangler reads a file
  of secrets by name, which the first half writes:

  ```bash
  node -e "const fs=require('fs');fs.writeFileSync(process.argv[2],JSON.stringify({FCM_SERVICE_ACCOUNT:fs.readFileSync(process.argv[1],'utf8')}))" /path/to/key.json /path/to/secrets.json && pnpm wrangler deploy --secrets-file /path/to/secrets.json
  ```

- **Every later deploy** keeps the key: `pnpm wrangler deploy`.
- **To change the key**, which takes effect at once:

  ```bash
  pnpm wrangler secret put FCM_SERVICE_ACCOUNT < /path/to/key.json
  ```

  In PowerShell: `Get-Content -Raw /path/to/key.json | pnpm wrangler secret put FCM_SERVICE_ACCOUNT`.

The free plan's 100,000 requests a day are shared by every Worker of the
account, and refused requests count too, so put a WAF rate limiting rule by IP
in front of `push.floti.dev`.
