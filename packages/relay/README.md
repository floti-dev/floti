# The push relay

Phones are notified through Google and Apple, with keys that cannot ship in
Floti. This Cloudflare Worker holds those keys: a Floti host sends it a sealed
message and a phone's address, and it hands the message on. It cannot
open a message, and it keeps and logs nothing.

## The request

`POST https://push.floti.dev/v1/send`, JSON, at most 8 KB:

```json
{ "to": { "kind": "fcm", "value": "<address>" }, "message": "<base64url>", "urgent": true, "ttl": 86400 }
```

- `kind` is the push service: `fcm` for Google, `apns` for Apple, and
  `apns-sandbox` for Apple's address of a development build.
- `message` is base64url without padding, at most 4,095 characters to Google,
  and to Apple what fits in 4,096 bytes with what is around it.
- `urgent` is true for a message that says something: it wakes the phone. False
  is for one that only takes back what another said (`gone`) and shows nothing.
  Apple is asked to try that one once and not to hold it.
- `ttl` is how long the push service may hold it, in whole seconds, up to four weeks.

On an iPhone an urgent message is a notification that says "Floti" and "A
session has news", with the sealed bytes beside it. The app's extension opens
them and puts in what they say. Those words stay where it cannot.

| Answer | `error` | Means |
|---|---|---|
| `202` | none, `{}` | Handed over |
| `400` | `malformed`, `unknown-kind` | Not a request it understands |
| `400` | `kind-not-available` | It has no key for that push service |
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
pnpm vitest run test/apns.test.ts    # and one for Apple
pnpm build                           # the bundle a deploy would upload; uploads nothing
```

None of it needs an account. `.github/workflows/relay.yml` runs the same.

Another push service is another `Sender` (`src/push.ts`), listed by its
address's kind in `src/relay.ts`.

## Deploying

By hand, from this folder, signed in with `pnpm cf auth login` to the account
that has the `floti.dev` zone. `pnpm cf` is Cloudflare's CLI at the version
`package.json` pins, with its usage data turned off (`cf.env`).

Google's key is a service account's that may send messages: in the Firebase console,
Project settings, Service accounts, make one and keep its file outside the
repository. Delete the files below once they are used.

- **The first deploy** brings the key along, because `cloudflare.config.ts`
  requires it and `cf` refuses to make the Worker without it. `cf` reads a JSON
  file of secrets by name, which the first command writes. In bash:

  ```bash
  node -e "const fs=require('fs');fs.writeFileSync(process.argv[2],JSON.stringify({FCM_SERVICE_ACCOUNT:fs.readFileSync(process.argv[1],'utf8')}))" /path/to/key.json /path/to/secrets.json
  pnpm cf deploy --secrets-file /path/to/secrets.json
  ```

  In PowerShell:

  ```powershell
  node -e "const fs=require('fs');fs.writeFileSync(process.argv[2],JSON.stringify({FCM_SERVICE_ACCOUNT:fs.readFileSync(process.argv[1],'utf8')}))" C:\path\to\key.json C:\path\to\secrets.json
  pnpm cf deploy --secrets-file C:\path\to\secrets.json
  ```

- **Every later deploy** keeps the key: `pnpm cf deploy`.
- **To change the key**, which takes effect at once, in bash:

  ```bash
  pnpm cf workers secrets update FCM_SERVICE_ACCOUNT --worker floti-push-relay --type secret_text < /path/to/key.json
  ```

  In PowerShell:

  ```powershell
  Get-Content -Raw C:\path\to\key.json | pnpm cf workers secrets update FCM_SERVICE_ACCOUNT --worker floti-push-relay --type secret_text
  ```

### Apple's key

Without it the relay deploys and serves Google, and answers
`kind-not-available` for an Apple address. It is three secrets, and Apple's
half works once all three are there:

- `APNS_KEY`, the `.p8` file: in Apple's developer account, Certificates,
  Identifiers & Profiles, Keys, make a key with Apple Push Notifications
  service, for both the sandbox and production. Apple lets it be downloaded
  once.
- `APNS_KEY_ID`, the ten characters Apple shows beside that key.
- `APNS_TEAM_ID`, the ten characters under Membership details.

Put them in once the Worker is there. In bash:

```bash
pnpm cf workers secrets update APNS_KEY --worker floti-push-relay --type secret_text < /path/to/AuthKey.p8
pnpm cf workers secrets update APNS_KEY_ID --worker floti-push-relay --type secret_text --text <key id>
pnpm cf workers secrets update APNS_TEAM_ID --worker floti-push-relay --type secret_text --text <team id>
```

In PowerShell the first is:

```powershell
Get-Content -Raw C:\path\to\AuthKey.p8 | pnpm cf workers secrets update APNS_KEY --worker floti-push-relay --type secret_text
```

They take effect at once, the same commands change them, and later deploys keep
them.

The free plan's 100,000 requests a day are shared by every Worker of the
account, and refused requests count too, so put a WAF rate limiting rule by IP
in front of `push.floti.dev`.
