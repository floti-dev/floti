# Security

What Floti treats as a secret, how a device reaches a host, and what the
browser pane may do. The network posture is in
[PACKAGING.md](PACKAGING.md#network-posture), stated identically in README,
SPEC 5 and the network posture comment in `shared/ipc.ts`; change all four
together. The agent tools listener's token and origin rules are in
[AGENT-TOOLS.md](AGENT-TOOLS.md#the-listener).

## Agent and GitHub credentials

- Never handle or store any agent's credential, or GitHub's. Each agent
  backend lists its credential paths (`credential_paths` in the host's
  `AgentBackend`), and nothing opens them. A sign-in is checked by the agent's
  own status command where it has one, by an artefact existing where it does
  not, and is Unknown otherwise. For Claude Code that is an artefact existing
  (`.credentials.json`, the onboarding record in `.claude.json`) or one of
  `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`,
  `CLAUDE_CODE_USE_BEDROCK` and `CLAUDE_CODE_USE_VERTEX` being set, asked by
  name and never by value (`agent/claude_code/sign_in.rs`). For Codex it is `codex login status`
  (`agent/codex/sign_in.rs`): its credentials are `auth.json` and
  `.sandbox-secrets` in its config folder (`$CODEX_HOME`, else `~/.codex`),
  or its entry in the OS's keyring where its config keeps the sign-in there,
  and none of them is opened. For a key, `codex login status` follows the way
  it signed in with a masked part of the key (its first and last few
  characters). Floti keeps the way only when it is one it knows (ChatGPT, an
  API key) and otherwise says just that it is signed in, so nothing else
  Codex printed is kept, logged or passed on. For Antigravity it is
  `agy login --status` (`agent/antigravity/sign_in.rs`), of which Floti
  keeps whether it is signed in and never the account it names. Its
  credential is `antigravity-oauth-token` in its state root
  (`~/.gemini/antigravity-cli`, listed in `credential_paths`), and its
  sign-in in the OS's credential store; neither is opened. A plugin of agy's
  may keep an `auth.json` of its own under `~/.gemini`; Floti's reading of
  agy's config skips every such file. For OpenCode it is `opencode auth list`
  (`agent/opencode/models.rs`), which names providers and no key. Never open those, `hosts.yml`, an
  agent's or GitHub's keyring entry or `GH_TOKEN`, and never run a command
  that prints a credential. The user opens any other file of theirs in Floti,
  wherever it is: `workspace/reading.rs` refuses these paths, `hosts.yml` and
  Floti's own keys, as spelled, where links lead, and by which file it is
  (`platform/file_identity`), so that a hard link or a share of the same
  computer opens none. It reads from the file it checked. In the state
  root, `cache/onboarding.json` says only whether agy's first-run setup is
  done, and of `settings.json` a launch keeps only the user's saved
  `permissions`, which name their folders and commands: they go into that
  launch's own settings file, owner-only, and are never logged, shown or
  sent. The session's agent-tools token is written into that launch's
  `.agents/mcp_config.json`, owner-only, because agy reads a server's header as written; it is never logged and goes with the launch
  folder. The same file also holds copies of the MCP server definitions of
  a composed workspace above the repository (its `.agents/mcp_config.json`,
  which agy's own walk stops short of), headers and environment included,
  as the user wrote them. The remedy for "not signed
  in" is a sentence naming the agent's login command (`claude` for Claude
  Code, `codex login` for Codex, `agy login` for Antigravity, `pi` and then
  `/login` for Pi, `opencode auth login` for OpenCode). Pi has no status command: it is signed in where
  `pi --offline --list-models` lists a model or a provider is, and Unknown
  otherwise. Its credentials are `auth.json`
  and `mcp-auth.json` in its folder (`~/.pi/agent`), never opened; only the
  time `auth.json` last changed is looked at. Whether a provider is signed in
  is `pi auth check --no-refresh`, never with `--credentials`, and signing in
  is `pi auth login` in a terminal of the user's. For llama.cpp, which `pi
  auth` does not know, both are Pi itself with an extension of Floti's
  (`agent/pi/extension/llama.ts`): it enters `/login llama.cpp` and says
  whether a login is configured, and reads neither the address nor the key.
- OpenCode's credentials are in its database, `opencode.db`, and in
  `auth.json` and `service.json`, in its folders. None is opened, the database
  not even for its conversations, and `opencode auth export`, which prints
  sign-ins, is never run. The server that is asked for past conversations
  would answer with every key and sign-in too: Floti asks it for sessions and
  their messages alone, and its password is random, made for that run, in its
  environment only and never logged. Its config files can hold a provider's
  key and a server's headers, so what Floti shows of one is chosen as it is
  parsed, and none is copied into a template (`agent/opencode/config.rs`).
- A launch never writes under `~/.pi/agent`. An action of the user or of an
  agent of theirs may write Pi's `models.json` and `settings.json` and run
  Pi's own commands (`agent/pi/setup`). `models.json` may hold a key: Floti
  takes one only as a variable's name or a command, tells one that is written
  there as "set", and sends it only to the server it is for, when that server
  is asked for its models. What undoes a change holds the file's text, so it
  stays in the host's memory and a client gets a number for it.
- `~/.claude/sessions` keeps a `<pid>.<sha256>.key` credential beside every
  `<pid>.json`. The host's Claude Code status reader
  (`agent/claude_code/status.rs`) reads `.json` files only; never widen it.
- `CLAUDE_CONFIG_DIR` moves credentials too, so a session pointed at a fixture
  home cannot sign in.

## Conversations and agents

- Every session can read the conversation of every other on its host with
  `session_read`, as any program of the user's can read the agents' own files.
  What was said in one, a secret pasted into it too, is open to the others.
- No agent tool returns a session's argv, which names the file its agent-tools
  token is in, or the command line of a process under it.

## Agent hooks

- Every Codex launch passes `--dangerously-bypass-hook-trust`, which is what
  lets Floti's own `floti hook codex`, given with `-c hooks.<Event>`, run at
  all. It skips Codex's review of every enabled hook layer for that launch,
  not Floti's alone: the user's own hooks in `~/.codex`, those of the
  plugins the user enabled, and a project's `.codex` hooks where the user
  trusted that folder in Codex. A folder the user has not trusted in Codex
  loads no `.codex` of its own, with or without the flag. So in a folder the
  user trusted, a hook a repository adds or changes later runs in a Floti
  launch without Codex asking first, as a project's hooks do in Claude Code.

## Browser pane

- The `persist:floti-browser` partition holds the user's cookies and logins.
  Main sets its permission, download and certificate handlers and its user
  agent, and opens pages in it. Cookies are handled only in main
  (`main/browserCookies.ts`): a cookie a page sets without an expiry is set
  again, the same in every other respect, to expire 30 days after it was last
  set, so a sign-in survives a restart; a cookie a site removes stays removed.
  No cookie's name or value is logged or sent to the renderer, the host or an
  agent tool. The only other call on what the partition stores is
  `clearStorageData`, and nothing reads its localStorage or any other
  credential. No password is saved: there is no password manager.
- Every navigation goes through `browserReachAllows` in `@floti/core`; an
  agent's restrictions are composed by `agentReach`. `file:` and custom schemes
  are refused there.
- A page's icon is fetched by main (`main/favicons.ts`) with `net.request` on
  the partition, only from an address the page's reach allows (an agent's page
  composes `agentReach`). Redirects are manual: each hop is checked in the
  request's `redirect` event and followed only if allowed, so a hop out of
  reach is never asked for, and at most three are followed. Only an `image/*`
  answer up to 64 KB is taken, and it reaches the window as a `data:` URL; the
  window fetches nothing.
- Self-signed certificates are accepted for loopback only, and there is no
  `certificate-error` handler. Downloads are refused and handed to the system
  browser. Every permission is denied but clipboard writing and fullscreen,
  and those only to a web page that has the keyboard; the microphone never
  ([Speech dictation](#speech-dictation)). Only the
  address bar searches, on Enter, with the engine in `browserSearch` (`off`
  refuses); nothing is sent while typing. Its suggestions are ranked in main
  from the history in `desktop.db` (`browser_history`), which records only the
  pages the user has, never a page an agent opened.
- No web page runs without Chromium's OS sandbox. A Linux Floti started with
  `--no-sandbox` (an AppImage's AppRun adds it where user namespaces are
  refused) opens no browser view and gives no session the browser tools, and
  a web page's panel shows the AppArmor profile that turns the sandbox on
  (`main/browser-sandbox.ts`, PACKAGING.md "The browser pane needs the
  sandbox"). The AppImage's menu entry carries no `--no-sandbox`.

## The plugin secret store

- The plugin secret store (`crates/host/src/plugins/secrets`) is the one
  place Floti keeps a secret of the user's, and only one the user typed into
  it; Floti's own keys are below. Each value
  is sealed by this OS's store for the user (`platform/secret_seal`) and
  refused when it cannot be; a value is filled in by the host, for an origin
  and a plugin the user allowed, and never sent to any client. Floti never reads a Claude or GitHub credential to put there.
- On macOS and Linux the seal's key lives in the Keychain or the Secret
  Service, and reading it can wait on the user (a Keychain prompt, which
  macOS shows again for each update of an ad-hoc signed `floti`, or a keyring
  to unlock). So the host reads it only the first time a value is saved or
  used, never as it starts, on a thread of its own that nothing waits for:
  a save or a use waits for it at most a few seconds, then is refused saying
  what to look for, and the read goes on. Settings > Plugins > Secrets, a plugin's page
  and `floti doctor` say the same while it waits or after it was refused; a
  refusal is asked again at the next use.

## Plugin pages on a phone

- A plugin's page in the phone app is answered by the app alone: the WebView
  asks the app for every file, a miss is a 404, and the page has the desktop's
  policy, `connect-src 'none'` included. `floti.fetch` is sent from the host
  under the plugin's manifest.
- On Android the app also runs a script of its own in every page, which tells it
  which ways a finger scrolls something there, and nothing else. It takes what it
  speaks through out of the page before the page's own scripts run.
- On an iPhone the page is served under a scheme of the app's own, and a content
  rule list blocks every load but that scheme's, `data:` and `blob:`, whatever
  the page's policy says. A page whose rule list cannot be made is not opened.
- **Known limit: WebRTC.** A page can open an `RTCPeerConnection` to a server
  of its choosing, send it anything it can read over UDP, and receive. The
  policy does not cover it, the proxy below does not carry UDP, and neither
  Android's WebView nor the iPhone's gives Floti a way to stop it. So a plugin is trusted with whatever
  its pages see, and the manifest's `network` list does not hold a page that
  means harm. The desktop is likely the same; it has not been tested in
  Electron.
- What else the policy does not cover, as `<link rel="preconnect">`, goes on
  Android to a proxy that is not there, and is stopped on an iPhone by the rule
  list, so a page opens no TCP connection. A video playlist (HLS) that names
  addresses elsewhere has not been tested on an iPhone, whose system fetches it.
- Every page is answered with `X-DNS-Prefetch-Control: off`, and a page's own
  tag that says otherwise is taken out. In a DNS log on the emulator's WebView,
  no name went out for a `dns-prefetch` or `preconnect` link, in the page or
  added by its script, nor for a plain link. That is what was seen there, not a
  promise of every WebView.
- Each plugin of each host has an origin of its own, so no page reads what
  another stored. Cookies are off. Once a plugin or its host is removed and its
  pages are closed, all its pages stored and the files the phone keeps of it
  are deleted. A plugin whose removal fails is tried again with
  the host's next list; what a removed host's pages stored is not.
- A plugin's id is its host's word. One that is not of the manifest's form names
  no origin and no folder.
- A session or a link needs a tap the browser saw in that page, used once. Those,
  another page and the sheet for a secret come only from the page in front, and
  after the user closes that sheet the plugin asks again only for a new tap. A
  secret typed on the phone goes to the host's secret store and nowhere else.

## A session's page on a phone

- A tap on a localhost link in a session or a terminal has the phone listen on
  its own `127.0.0.1`, never on another address, and carry each connection to
  the host as a `sessions:port` stream (`crates/mobile-core/src/ports.rs`). The
  host's rule is the same as for a computer: only a port that a running
  session's own processes listen on. There is one such port at a time.
- It closes when the user closes the page, or is back in the app with no small
  window of it, when the session ends or the host is removed, when the app's
  process ends, and after ten minutes with no connection to it. After Home with
  the page open, a connection the page keeps, as hot reload's, can hold it open
  until the user is back in the app or the process ends.
- While it is open any app on the phone can connect to it, as any program can
  to a server on a computer's loopback.
- The page opens in the phone's browser (a Custom Tab on Android, a
  `SFSafariViewController` on an iPhone) and never in a WebView of the app's,
  so its cookies and storage are the browser's. The app itself still allows no
  unencrypted traffic of its own.
- On Android the browser binds to a service of the app's while the page is in
  sight or in a small window, which keeps the app's process running for that
  time and shows no notification. Any app may bind to it, and it answers nothing:
  one that does can keep the process, and the port of a small window that was
  dismissed until the ten minutes are over, but never has the app count as in
  front.
- No port, address or content of a page is logged.

## Pictures on a phone

- A picture that is sent is written anew from its pixels on the phone
  (`packages/mobile/modules/pictures`): what a photo says of where, when and
  with what it was taken never leaves. One that cannot be read is not sent.
- The app has no permission to the photo library: the system's picker hands over
  what the user chose. The app asks for the camera the first time it scans a code
  or takes a picture. A code is read on the phone, and no frame of the camera is
  kept or sent. A picture is taken by the camera's own app on Android and by the
  system's camera within the app on an iPhone. What was chosen or
  taken is in a file that is deleted as soon as it is read or given up, and when
  the app starts.
- Pictures are held in memory alone, up to a limit, and are never logged.

## Notifications on a phone

- With **Notifications** off, as it is until the user turns it on, the phone has
  no push address, and Firebase is not started. Turning it off tells each host at
  its next connection, deletes the address at Google or ends it at Apple, and
  deletes what the phone kept, but for replies that did not get there and which
  prompts were answered.
- A host seals each message for a key the phone made for that alone, and with its
  own, so the relay and Google or Apple carry bytes they cannot read and the phone shows
  only what a host with a pinned key sealed. On Android a message that no such host
  sealed is dropped, as is one that came before. Google or Apple learns that a message came to
  the phone, when and how large. Analytics and delivery metrics are off.
- Notifications work without JavaScript, so the phone keeps a copy of what a login
  takes and the messages' private key: the hosts with their pinned keys, and the
  phone's device key. It is sealed by a key of its own in the phone's keystore, in
  the app's folder that no backup takes. It is replaced when a host or its keys
  change, a removed host goes with it, and it is deleted when the switch goes off.
  The phone's SSH key stays in the keystore, which is asked to sign.
- On an iPhone that copy is in the keychain, readable from the first unlock after
  a start and never on another device. The extension that opens messages reads an
  item of its own, in the group it shares with the app: the messages' key and the
  hosts' names and pinned keys, and nothing a login takes. iOS may keep what is in
  the keychain when the app is removed, so turn the switch off first to delete it.
- An iPhone shows something for every message that wakes it. One that cannot be
  opened is shown as Apple passed it on, which says only that a session has news.
  For one that came before, or after something newer, it shows the newest it was
  sent again, without a sound. The app acts on a button only where it or its
  extension opened the message, which each marks with a key made from the
  messages' own, so nobody else can put other words over a prompt's buttons.
- Beside it is a file of what was told, so nothing is told twice: ids and times,
  and no name and no word of a session. On an iPhone it also keeps the newest
  messages, sealed as they came, and what opens them there is given the messages'
  key and the hosts' names and pinned keys, never the phone's device key.
- A notification shows the agent's last message, what it asks or what it wrote to
  the user. It is private: a lock screen set to hide sensitive content, or an iPhone
  set to hide previews, shows only that there is one. No message, name or address is logged.
- The app tells each host that it is in use when it comes to the front, and when a
  notification is answered: nothing of when, or of what the user does there.
- **Reply** and **Allow** need the phone unlocked; **Deny** and **When I’m
  needed** do not. A button answers the prompt it was shown for and no other. A
  prompt whose text was cut has no Allow, as the user has not seen all of it.
- An answer is sent over SSH to the host's pinned keys, as the app connects. It
  starts no host. It is kept sealed until it is known how it went, and a reply that
  did not get there until the user uses it.
- A tap opens a link that names a session, given to Floti alone. Another app may
  send one too: it opens that session's page and does nothing in it. The services
  and receivers take nothing from other apps, but for a debug build's stand-in for
  Google.

## Reaching a computer from anywhere

- A host whose **Allow phone access from any network** is on, which it is not
  until the user or an agent of theirs turns it on, can be connected to through a relay
  (`crates/host/src/route`). Off, it opens no socket, contacts no relay and
  looks nothing up.
- It leads to two places: `127.0.0.1` at the port in the host's own settings,
  where the computer's SSH server is, and the host itself, for
  [a phone added by a code](#a-phone-added-by-a-code). Nothing a caller sends
  names a port or an address.
- Whoever comes for SSH opens with a 256-bit secret, compared in constant time.
  Until it has proven right the host reads nothing beyond it and does not
  connect to the SSH server. A wrong secret ends the connection.
- Whoever has not proven themselves yet, for either place, can send no more than
  a kilobyte and has 10 seconds. 16 may be at it at once, and one more takes the
  place of the oldest, so callers who say nothing do not keep a phone out.
- iroh does send UDP packets before that: as the two ends look for a direct way,
  the host probes the addresses a connected caller names as its own, 32 at most.
  They carry no data, and open no connection.
- The SSH server sees these logins as coming from `127.0.0.1`. A rule in its
  configuration that trusts that address (`Match Address 127.0.0.1`) holds for
  them too, and a penalty for failed logins falls on all of them together.
- That secret only keeps strangers away from SSH. Who gets in is decided there,
  as on any other way: the phone signs in with its key and checks the pinned
  SSH host key and Floti host key.
- The address is a public key, the secret and the relays' URLs. The host keeps
  the key's private half and the secret in one owner-only file (`route.key`).
  It tells the address to clients that are logged in, over the protocol, and to
  nobody else. A phone learns it on a connection it made another way, and keeps
  it with the host's pinned keys, sealed as they are. It is never logged, and
  the desktop app does not pass it on to its window's components or tools.
- The phone keeps up to four of the computer's own network addresses that it
  was reached at with no relay between, with the pinned keys and sealed as they
  are. They are never logged, shown or put in an error or a push message, and go
  once the host is given another address. Each new connection sends its first
  packet to them. On another network that packet may come to a stranger's
  device: it names Floti's protocol and neither the computer nor its key, and
  nobody without that key can answer it.
- **New address** makes another secret. The old one opens nothing from then on,
  and what came by it ends within a few seconds. The key stays, so the phones
  added by a code still find the host. They are ended by removing them.
- A relay sees the addresses that talk through it, when and how much. What it
  passes on is encrypted between the phone and the computer by iroh, and SSH is
  inside that.
- An app that goes to a host's own door more than once does so with one iroh key
  for each host, until the app is closed or the host is removed. So a relay can
  tell that those connections are the same phone's. Each way for SSH has a key of
  its own.
- With the public relays the host contacts all of them to find the nearest, and
  each sees the computer's address.
- Connecting takes no secret. Whoever can send to the host's UDP port can
  connect, and learns its public key by that; whoever has the key can connect
  through a relay. Either can make the host tell them the network addresses it
  might be reached at directly, which iroh exchanges before the secret is due.
  They reach nothing by that.

## Sharing web pages

A host whose **Share web pages** is on, which it is not until the user or an
agent of theirs turns it on, shares servers its sessions run through
the Tailscale on that computer (`crates/host/src/server/features/shares`).

- **Who can open one.** Everyone on the user's tailnet that its access rules let
  reach the computer: other people it was shared with too. Floti asks for no
  password; the server's own sign-in, if it has one, is what is left. Nobody
  outside the tailnet can, unless a public link is made.
- **The computer's name becomes public.** Tailscale gets a certificate for
  `<computer>.<tailnet>.ts.net`, and certificates are listed in public records.
  What is shared is not listed.
- **What is shared by itself** is a port of a running session's own process tree
  that answers `GET /` with an HTML page. Any other server of a session, such as
  an API or a database's admin port, is shared only when the user asks for it on
  that port, or an agent in the same session tree does (`share_link`).
- **A public link opens a server for anyone on the internet who has it**, with
  no sign-in of Tailscale's or Floti's. It is made only when the user, or an
  agent in the same session tree with `public` on `share_link`, asks for that
  port, and never by itself. It lasts for that one ask: whatever ends it, it is
  not made again until somebody asks. It stands beside the link on the tailnet,
  is marked Public wherever the server shows, whoever asked for it, and has its
  own Stop sharing. A link is no secret: its address is the computer's public
  name, and strangers' scanners find such names. It is a `tailscale funnel`
  command in the foreground, and the user's account has to allow Funnel. Every
  rule below holds for it too.
- **A debugger's port never is**, whoever asks: whoever reaches one runs code as
  the user. Floti knows one by its answer to `/json/version`, which Node's
  inspector and Chromium's remote debugging give, before it asks or shares
  anything else. A port that does not answer that question in time is not shared.
- **A share leads to the session's own program.** Windows and macOS let one
  program listen on every address of a port and another on its loopback address,
  and give a connection there to the second. Each look reads every listener on
  the computer: a port where another program would answer is not shared, and its
  share ends. So does one whose ports could not be read twice in a row, or not
  in time. On Linux and macOS another user's listeners may not be seen.
- **It ends** with the server, the session, Stop sharing, the switch and the
  host. A share is a `tailscale serve` or `funnel` command in the foreground that ends with
  the host, however the host ends, and Tailscale drops what such a command
  shares when it ends. Never `--bg`, which would stay. A share still being made
  is called off, or ended as soon as it is there, and a stop answers only then.
  What was asked for before a stop, or before the switch went off, is not made
  after it.
- **What the user shares with Tailscale themselves is left alone.** What is
  served is read before each share, and a port that is taken is not used.
- A server that listens past loopback is shared on another port, as its own is
  open to the tailnet already.
- A server that speaks TLS itself is shared with whatever certificate it has:
  Tailscale reaches it over this computer's loopback only.
- `tailscale serve` tells the server who opens it, in `Tailscale-User-*`
  headers.
- While it is on, sessions start with this computer's own name in
  `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS`, for Vite to answer to: that name
  alone, not all of `.ts.net`. A value the user has set is kept.
- The names of the computer and the tailnet are never logged.

An artifact is shared by the same switch and the same commands, and by these
rules of its own:

- **Only when it is asked for**, by the user or by an agent of any session,
  since every session has the artifacts alike: on the tailnet, publicly or both.
  What keeps the user safe is that they see it: a public link is marked Public
  wherever the artifact shows, whoever asked for it, with Stop sharing beside it.
- **A link lasts until it is stopped** or the artifact is deleted. The host makes
  it again after a restart and once **Share web pages** is on again, a public one
  too, at the same address. While the switch is off clients show each one that
  would come back, and it can be stopped. The address
  has 128 random bits, so knowing the computer's name does not lead to it, and it
  is never logged. One that was stopped answers 404 for good: shared again, the
  artifact gets another.
- **Nothing else is reached by it.** A share leads to a listener of the host's on
  `127.0.0.1`, one for each reach, open only while something is shared there. It
  answers `GET` and `HEAD` for the files of the newest version of what is linked
  for that reach now, asked under this computer's name, and 404 to anything else:
  what is shared on the other reach only, older versions, the Markdown a page was
  made from. It reads no request body.
- **An agent's public link is kept only once it is up and the agent is told.** A
  call that is cancelled, whose connection closes or that takes too long leaves
  none. An agent that publishes a next version of a public artifact is told that
  everybody with the link sees it.
- **A visitor holds little of the computer.** Each listener serves 64 connections
  at once, reads files in pieces of 64 KiB as they are taken, four reads at a time,
  and closes a connection on which nothing moves for 30 seconds. A stop ends a
  download under way.
- **The page can do what it can in the app** and no more: it is served with the
  same policy (`HEADERS`), on an opaque origin with no network, form or frame.
  Everything in the newest version's folder can be read by whoever has the link.

## Speech dictation

A host whose **Speech dictation** is on, which it is not until the user or an agent
of theirs turns it on, writes down what is said to a client
(`crates/host/src/speech`).

- **What is said is kept nowhere.** The sound and the text are in the memory of
  the host and of its engine, from the connection they come on to the one the
  text goes back on. Neither is written to a disk or a log, and the types that
  hold them print only their length. What the engine prints is thrown away.
  The one exception is for a user who made the folder `speech-samples` in the
  host's data folder by hand. While it is there, each dictation leaves its sound
  (`.wav`) and a `.json` in it, with its texts and the custom words and names
  they were written with, in files only the user can open. The folder may be a
  link the user made, to another disk for example. Floti never makes the
  folder, deletes nothing in it and sends nothing of it anywhere
  (`speech/samples.rs`).
- **How long the phone app took is kept only in a folder like it.** While the user
  has a folder `phone-timings` in the host's data folder, made by hand, the phone
  sends its own host how long each connection and each opening of a chat took, and
  the host writes them there, in files only the user can open
  (`server/features/timings.rs`). A timing can hold only numbers, booleans and
  fixed words, such as the kind of network: no session, name, address or message.
  Without the folder the phone sends none. Floti never makes the folder, deletes
  nothing in it and sends nothing of it anywhere.
- **What is cleaned up is cleaned up there too.** The text goes back to the same
  engine for its words to be marked, in memory, and rules in the host do the
  rest (`crates/speech-cleanup`). They leave words out and move them, and cannot
  write one that was not said, but for a name that stands for one.
- **A recording is its connection's.** No other client can add to it, finish it
  or cancel it, and it goes with the connection. It holds 10 minutes at most,
  and one nobody finishes is thrown away after 11.
- **What is downloaded is checked.** Each file has its address, size and SHA-256
  in the host (`speech/pieces.rs`), comes over https, is hashed as it arrives
  and takes its name only once the hash is right. The engine among them is a
  program that runs with the user's rights, as `floti` does. What is in place
  is hashed again only when an engine cannot load it.
- **Only its own files are touched**, by the names in the list and in the record
  beside them. The folder may be a link to another disk; a link in the place of
  one of its files is unlinked, never read or written through.
- **The microphone is for Floti's own page alone.** Main allows `media` only to a
  main frame whose address and origin are both that page's, and only for sound
  by itself (`main/plugins/guards.ts`): a plugin's page, an artifact, a web page and any
  frame are refused, and so is a camera from anybody. A panel in a window of its
  own is drawn by Floti's page, which does the listening.
- **It is open only while Floti listens.** It opens as the user holds the key or
  presses the microphone and closes as that ends, and Floti shows that it listens
  for as long as it does: it ends when the window that shows it is minimized or
  hidden, and when the computer sleeps or is locked. The desktop sends the sound to the host of its own
  computer alone, also when the session is on another one, and keeps none of it.
  No agent tool starts it.
- **A phone's microphone** is asked for at the first press that would listen, and
  is open from a press until it is let go, or until the next. It closes at once
  as the app goes behind, the phone is locked, a call comes in or another screen
  opens (`packages/mobile/modules/microphone`). The sound goes over the phone's
  own connection to the computer of the session on show and nowhere else. It is in the
  phone's memory until it is sent, and never in a file, a log or an error.

## Local models

A session on a model of the host's own computer reaches it through the host
(`crates/host/src/local_models`).

- **The way in is the agent tools' listener**, on `127.0.0.1`, with its checks in
  their order: the origin, the session's token, whether that token's grant names
  the route, the method and the size, and only then the body, of 64 MB at most.
  The token is looked at again once the body is in and once more before it is
  passed on, so nothing a session sent runs after it has ended.
  A session of a backend that runs on no local model is not granted it. The list
  of models, also held back until it changes, and two addresses for a model's
  answer are answered and no other; none of them changes a model, an option or a
  file.
- **llama.cpp's own server is reached by the host alone.** It listens on
  `127.0.0.1` and answers only to a key made for that run, which no session is
  given and no command line shows: it is in the process's environment. Before
  the key or a word of a session goes to the port, the OS's own table has to say
  that the process Floti started listens there. Where another does, ours is
  ended and started at another port. The host asks it directly, through no
  proxy, and follows no redirect.
- **A model server of the user's is asked at its address alone**, through no
  proxy and following no redirect, and with no key: Floti keeps none, and one
  that wants a key is not used. By itself the host asks only `127.0.0.1` at
  three ports. Any other address is one the user added, or an agent they asked,
  with a toast and Undo. A session names a model and never an address.
- **It fetches nothing for a session.** A picture or sound given as an address,
  a web page's or a file's, is refused; only one that is in the request is
  passed on (`server/media.rs`).
- **Its options are Floti's.** It is started with a fixed command line, with its
  web page and its own tools off, and with every `LLAMA_` variable of the user's
  taken out of its environment. The further options a user
  sets for a model go into its file one to a line, after a check: only those on a
  list of what tunes a model are taken (`TUNING` in `server/preset.rs`), so one
  a newer llama.cpp adds is refused until it is put there. None on it fetches
  something, writes a file, runs a program or opens an address, and a file one
  of them names has to be on this computer. The options in a preset file of the
  user's (`preset_file.rs`) go through the same check, and one that is not on the
  list, such as an address, a port, a key or a log, is left out. Floti's own file
  has no way to write a line break, a `;` or a `#`, so a model whose path has one is left out of it and
  shown with the reason.
- **What is downloaded is checked**, as for Speech dictation, and hashed again
  from the open file right before it is unpacked. An archive that holds a path,
  or a link to anything but a file beside it, is refused whole; a library's
  shorter names become files, and no link is made. What stands unpacked is
  trusted from then on, as any installed program is.
- **It goes into a folder of Floti's own**, in the one a user chose too. A folder
  of that name that Floti did not make is not written to, run from or deleted.
  Deleting takes the files Floti's own lists name, and a folder once it is
  empty, and follows no link.
- **Nothing is waited for without end.** A model that neither loads further nor
  reads for 15 minutes, or an answer of which nothing comes for 10, is ended
  with its server. An answer that is no stream is 64 MB at most, an error 64 KB.
- **Nothing said is kept or logged.** What a session asks and is answered is in
  memory on its way through. What the server prints can hold it, and is read for
  the few words that tell why a model did not load, and thrown away. No log has a
  model's name, a path of one or a key.

## Artifacts

A page an agent publishes (`server/features/artifacts`) is untrusted: an agent
wrote it, from whatever it read.

- What may be published is decided on the resolved path: in any folder, but
  at or under no agent's config folder or credential path, GitHub's
  `hosts.yml` or Floti's own data, log and config folders, and with no link out of
  the page's folder. A file the session's rules deny reading is refused by its path
  and by where that leads. A dotfile is left out, whatever link or short name leads
  to it, and a folder with a `.git` is refused.
- A page is shown under one policy on every device: an opaque origin with no
  network, form, frame or storage. The host sends the policy with the version, and a
  viewer adds nothing to it.
- A client asks for a file by a path the version lists, and any other is a 404.
- On the desktop a page is in a frame with `sandbox="allow-scripts"`, on
  `floti-page:` with an origin per host and artifact, so its policy's `'self'` is
  its own files and no other artifact's. The scheme has CORS so that the page's
  module scripts load, and no fetch.
- No policy stops a page from navigating itself, and an address can carry what the
  page holds. So the window's own `frame-src` names Floti's schemes alone, which
  refuses an address outside before it is asked for, and main refuses every
  navigation of an artifact's frame but to that artifact's own files
  (`main/artifacts/guards.ts`). Only Floti's window may frame one.
  A page is given no permission, and a new window is refused.
- A page's script may call `focus()`, so its frame keeps the keyboard only after a
  press in it or Tab; otherwise what had the focus gets it back
  (`renderer/src/app/artifactFocus.ts`).
- A page can draw what it likes in its frame, and a picture of it is kept: it is of
  that part of the window alone, taken while nothing of Floti's is over it.
- On a phone it goes the way [a plugin's page](#plugin-pages-on-a-phone) does,
  WebRTC's limit included. An artifact has an origin of its own in place of
  `'self'`, and what it asks for elsewhere, a link followed too, gets nothing and
  leaves the page as it is.

## A phone added by a code

A phone can reach the host with no SSH server and no login: the user has the
host show a code and scans it (`crates/host/src/phones`, the door in
`crates/host/src/route/door.rs`).

- Such a phone comes to the host's own door on the route, where the host serves
  it as any other device once it is let in. The Noise handshake proves both
  ends: the phone holds the host to the key in the code, and the host lets the
  phone in by the key it proves.
- A key is let in there only when it is on the host's list, or when it comes
  with the secret of a live code, which puts it on the list and spends the code
  in one step. Anybody else's connection is closed before the host has answered
  the handshake. The host's own key is not let in there.
- A phone on the list may put `hello` and asks for its first lists in its first
  message (`floti-protocol`'s `early`), so that one trip brings it what it shows.
  Anybody on the way, a relay or a Wi-Fi, can record that message and send it
  again, and nothing in it tells the copy from the first. So:
  - It may ask only for what reads: the sessions, which of them crashed, what
    they are doing, the panels and the groups. The host has the list. A
    connection whose early message has anything else in it ends with no answer,
    and so does one that comes with a code.
  - Whoever sends a copy cannot read the answer. That takes the phone's one-time
    key, which it never sent. They see how large the answer is, and when.
  - Until something opens on the connection that only the holder of that key can
    have written, it counts as nobody: it is in no list of devices or phones,
    holds back no notification, is sent nothing beyond those answers, and has the
    time, the room and the places of whoever has proven nothing. No more lists are
    read for such messages at once than there are those places, also for
    connections that have gone. A phone that is removed meanwhile is sent nothing
    more.
  - The host turns away a one-time key it has seen in the last 10 seconds, and
    any new one while it remembers as many as it does at most. That saves work,
    and nothing rests on it.
  - A thief of the host's private key can read the early messages they kept, as
    they are made for that key alone. They hold the phone's name and what its
    app speaks, and nothing secret. Everything after them has keys of its own.
  - A phone sends one only to the key it has pinned, once the host with that key
    has said that it takes them. If the host closes the connection for no reason,
    or because it cannot read the message, the phone says the same things one after
    another. Anything else the host has against it is told at once.
  - It may go along with QUIC's own first packet, before the two ends have
    finished that handshake. What comes so may be a copy too, so the host takes
    nothing else there: a code, or a first message with nothing early in it,
    ends the connection.
- This holds for that door alone. The local socket and `floti connect` let in
  any key, as [the login](#access-keys-and-devices) decides there.
- A code holds the public key of the route, the host's public key, a 256-bit
  secret and the user's own relay where there is one. It works once, for 10
  minutes, and only while the connection that asked for it is open. Asking again
  ends the one before. The host holds it in memory only and compares it in
  constant time.
- Whoever sees a code while it works can add their own phone with it, and an
  added phone may do all that the user's other devices may. So it is never
  logged or printed by `Debug`, and shown only on the desktop's page and by
  `floti phone add`. A phone that was added is on the list for the user to see.
- `floti phone add` and `floti phone remove` refuse inside a session, whose
  records would keep the code. The host marks every session it starts with
  `FLOTI_SESSION` (`session/env.rs`), a command an agent runs with `agents_run`
  too, and takes the mark out of what it inherited itself. A plain terminal has
  none, so the user runs them there, from a phone too: whoever holds a phone
  that was added can add another through one. The list of plain terminals, with
  their titles, folders and programs, goes to every device that is let in, and
  to no agent tool. `floti phone list` runs anywhere: it shows
  no code and changes nothing. This keeps an agent from it by accident: one that
  clears its environment, or speaks to the local socket itself, runs as the user
  and is let in as the user is.
- The list is an owner-only file in the host's data folder (`phones.json`): each
  phone's public key, name, when it was added and when it was last here. One
  that cannot be read lets nobody in.
- Removing a phone takes it off the list, ends its connections by the door at
  once, also one that has not said `hello` yet, and forgets where its
  notifications go. It needs a new code to come back. Its sessions keep running.
- Asking for a code turns **Allow phone access from any network** on.

## Notifications sent to a phone

- A phone that has notifications on registers over the protocol, on a login of
  its own: the address its push service knows it by, and a public key made for
  these messages. The host keeps both under the device key that connection
  proved, so a device changes only its own. While none is registered the host
  contacts no push relay and looks nothing up.
- Each message is sealed on the host with Noise (`Noise_K`) from the host's key
  to the phone's. Only the phone can open it, and it can tell which of its hosts
  sent it. What it holds, all of it sealed: the session's name, agent and
  folder's name, what the agent said last, asks or wrote to the user
  (`notify_user`), and what a prompt can be answered with.
- The push relay sees the computer's address, the phone's push address, the
  size of a message, when it was sent and whether it is urgent. The phone's push
  service, Google or Apple, sees the same but for the computer's address: to it,
  messages come from the relay. Neither can read one, change one unnoticed or
  make one up. What Apple shows before a message is opened says only that a
  session has news.
- A relay or a push service can drop a message, hold it back or deliver it
  twice. A phone knows one it has had by its id.
- The registrations are in one owner-only file (`push.phones`). A thief of it
  learns the phones' push addresses and public keys, and can read nothing sent
  to them. It also learns which device Floti was last used on, by its key: no
  time and no history of use is kept or logged. With the host's own key
  (`host.key`) as well, a thief could send them
  messages as this host.
- A registration goes when the phone turns notifications off, when the push
  service says the address is gone, and after 60 days without the phone
  connecting.
- No address, text or prompt is logged. A log names a phone by its device key's
  fingerprint, and an answer of the relay by its status.

## The release signing key

- Every file a release carries is signed with the project's minisign key
  (PACKAGING.md, "Signatures and attestations"). Its public half is
  `crates/host/src/update/minisign.pub`, built into floti, and is the only key
  `floti update` trusts. A file is checked by hand with
  `minisign -Vm <file> -P <public key>`, which must print the trusted comment
  `floti <version> <file>`.
- The secret half is kept only in the `release` environment of the
  repository, as `MINISIGN_SECRET_KEY`. That environment is a prerequisite the
  owner creates, with a deployment branch policy admitting `main` alone,
  before the secret is set in it (PACKAGING.md, "The release environment",
  has the commands). A repository secret of that name must never exist: every
  job could read it. The `sign` job in `release.yml` is the one job that names
  it, and two of its steps read it: one to confirm it is set, one to sign. `scripts/minisign.mjs` writes it
  to an owner-only file in a folder of its own under `$RUNNER_TEMP` and removes
  that folder before the step ends, whether signing worked or not. It never
  reaches a file in the workspace, a log, an artifact, minisign's environment
  or a command line.
- A dry run signs with a key pair made in that run, whose secret half is
  removed in the step that made it, and never reads the `release` environment.
- Each release's files also carry a GitHub build attestation, made in
  `publish`, the only job with `attestations: write`.

## The website credential

A stable release copies the install scripts and the update manifest to
floti.dev (PACKAGING.md, "floti.dev", has the owner's setup). Its credential
is a secret of the `release` environment, never a repository secret, and is
read by one job, which runs after `publish` and never in a dry run or for a
preview.

- `PAGES_DEPLOY_KEY` is the private half of an SSH deploy key with write
  access to floti-dev/floti-dev.github.io, the site served as floti.dev, and
  nothing else. Only the `floti-dev` job names it: one step confirms it is
  set, and the other writes it to an owner-only file in a folder of its own
  under `$RUNNER_TEMP`, runs the one `git push` with `BatchMode=yes` and
  GitHub's host keys from its API, and removes the folder when the step ends. A leaked key could change the install scripts
  people pipe into a shell, so it is revoked on the site's deploy keys page
  and replaced; `floti update` would still refuse a manifest it changed,
  whose signature the project's key did not make.
- The job pins `actions/checkout`, `actions/setup-node` and
  `actions/download-artifact` by commit, runs no third-party action, and has
  `contents: read` only. It fetches the SHA-256 list the release published
  and checks its signature against the committed public key before using
  it. It publishes what `assemble` built and `sign` signed, and pushes
  nothing unless each install script is, byte for byte, the script that list
  makes (so it carries exactly the published SHA-256s), and `update.json`'s
  signature verifies against the committed key and its floti files and
  SHA-256s are that list's.

## Access, keys and devices

- The user's login is the access to Floti. The host serves whatever reaches
  its local socket, which only the user's OS account can open, once its Noise
  handshake completes: a client on the host's computer, or one that comes
  through `floti connect` over the user's own ssh or command. Every such
  device is served every channel, as the user could at the host; Floti adds
  no approval, role or prompt of its own, and lets every key in there. Only
  [the phones added by a code](#a-phone-added-by-a-code), which come with no
  login, are on a list. The host keeps its host key (`host.key`) in its data
  folder; at start it deletes any `devices.json` and `enrolment.json`
  in its data folder (`RETIRED_FILES` in `server/mod.rs`). Each client
  keeps its device key (`device.key`) and the host key it pinned
  (`host.pub`) at its first connection, and refuses a host that proves
  another, naming the host, until the user removes it and adds it again.
  Each is an owner-only file (`platform/private_files`): `0600` on macOS and
  Linux, an access list naming only the user on Windows, with a Medium
  integrity label, as the host's pipes have (`platform/socket/windows.rs`).
  A host that `floti connect` starts from an administrator's SSH login on
  Windows with nobody signed in at the PC runs elevated, and so do the
  sessions it starts: OpenSSH gives such a login the full administrator
  token. The Medium label is what lets the
  same user's ordinary, non-elevated processes, the desktop app included,
  open that host's pipe and so drive those elevated sessions. No other
  account can, since the access list names this user alone. That is the
  price of starting a host with nobody signed in. With the user signed in at
  the desktop, an elevated login never starts one itself: it has Task
  Scheduler start the host in the desktop session with that session's own,
  not elevated, token (`LeastPrivilege`; an account with no such token, such
  as one with UAC off, is elevated at its desktop too), and where that fails
  it says to open Floti there.
  The device key
  names the device in the attached list (`devices:attached`, Settings >
  Computers & phones) and records which sessions it started, so quitting a client ends
  only its own. Disconnect there (`devices:disconnect`) closes every
  connection of a device's key to that host at once and leaves its sessions
  running; taking its SSH key away is what keeps it out. A private key is
  never logged, printed, sent to another client or put in a session's
  environment; logs name a key by its fingerprint, and a client that fails
  the handshake is closed without a byte. Keys and the Noise sessions they
  prove come from snow, through `floti_protocol::noise`; never hand-rolled
  crypto.
- The phone may add its own public key to a computer over a sign-in with a
  password the user types for it, which is used once, sent only to a computer
  that proves the SSH host key first seen there, and never kept.
