# Architecture

How Floti and Floti are put together: what each process owns, how sessions live
and end, what a window shows of them, and how the browser pane, overlays,
templates, Files and the other surfaces behave. CLAUDE.md lists the
rules an agent must not break; this is the behaviour behind them. The agent
tools are in [AGENT-TOOLS.md](AGENT-TOOLS.md), plugins in
[PLUGINS.md](PLUGINS.md), and credentials and keys in
[SECURITY.md](SECURITY.md).

## Processes and what each owns

- Every channel a Floti page uses is declared in `shared/ipc.ts`. The preload
  exposes three generic functions; a feature adds a channel, not a bridge
  method. `term:*` (the spike page's single pty) and `session:*` (the host's
  sessions) never mix.
- Each Floti page (the window, and the guided first run's setup window while
  it is open) reaches the host over its own protocol connection, which main
  pipes to a bridge unread (`hostLink:*`); the bridge holds the device key,
  never a window. Electron IPC carries only what `channels/boundary.rs` lists
  as client-only: `registerIpc` registers nothing else, and a page's router (`app/host/router.ts`) refuses
  any other channel at once. `e2e/boundary.spec.ts` fails naming any channel
  that crossed. Main runs no session, terminal, config reader, content,
  template or scan service of its own; those are the host's.
- A host connection reads, routes and writes on one task, so a handler that
  ran blocking work there would hold up every key typed into that
  connection's sessions and all their output. A request whose work reads the
  disk, starts or ends a process, runs a program such as `git`, or holds the
  store's lock (or a lock held across any of those) is served from
  `server/features/blocking.rs` with `handle_blocking` (a read, or a change
  that may run beside others, such as a session's start), `handle_ordered` (a
  change, after every change to the same feature routed before it) or
  `handle_keyed` (a change to one or more things, such as sessions by id,
  after every change routed before it to any of them, and beside changes to
  others): its work starts on the runtime's blocking threads as it is routed,
  and the connection answers once it ends. Only an answer from memory runs
  inline. The router records how it serves each channel, and a host test
  (`server/features/tests.rs`) fails naming any channel served inline that
  is not on its list of answers from memory, each listed with why; it
  builds both routers a connection may be served by, a client's and the
  host's own shell's. A feature's queue is named beside its routes. A
  connection keeps the blocking work its requests have running, and
  `host:quit` and the carrying out of `host:stop` wait for what that
  connection asked for before them, so a start asked just before a quit
  ends with it rather than outliving it. No blocking work waits on a
  person, so neither can. Reads answer side by side, so
  two reads of one file can land out of order: a document's reload
  (`useDocument`) keeps only the latest ask's answer, and the file panels
  (`useFiles`) drop one that lands after a newer. The window sends `git:refresh` each time it gets the focus
  back; one refresh runs at a time, and those asked for while it runs share
  one more (`workspace/discovery/sweeps.rs`).
- What a window answers for a host, it answers on its own connection to that
  host: the floti-desktop tools (`agentDesktop:call`, which it declares
  `desktop` for, `renderer/src/app/host/desktopTools.ts`), and which of that
  host's sessions are on screen and whether its OS window is in front
  (`session:focus`). Main's link to this PC's host answers the browser tools
  (`agentBrowser:call`, declared with `browser`), because the browser pane is
  main's ([AGENT-TOOLS.md](AGENT-TOOLS.md#floti-desktop)). Main writes what
  it prints to `main.log` beside the host's `host.log` (`main/mainLog.ts`),
  and the window reads its latest lines on the client-only `ownLog:tail` for
  `desktop_log`.
- The host never opens `desktop.db` or learns Floti's data folder. What only
  `desktop.db` holds (archived conversations whose transcript is gone, their
  usage, History's names) main reads through core's
  read-only pages (`store/copy.ts`) and sends on `carry:*`, in batches, until
  the host records in `floti.db` that the copy finished
  (`main/host/own-data.ts`). The host's merge keeps what it already holds,
  and a copy that stops part way is sent again at the next connect. Config
  file versions kept in `desktop.db` are not copied; those already in
  `floti.db` stay there.
- A setting is kept where it acts. What governs a host's sessions (the tool
  families' switches, Let sessions start agents, the five agent limits, the
  `claude` executable, the shell, the archive's ceiling), the
  folders it scans and its update check are host settings: fields of
  `HostSettings` in `floti.db` (`crates/host/src/workspace/settings.rs`),
  read and written by any client over that host's own connection
  (`settings:read`, `settings:write`). Every accepted write reaches every
  subscribed client as `settings:changed`, so every window attached to a host
  shows the same values and no device pushes its own over another's.
  Everything else is the device's, in `desktop.db`, including the browser
  pane's reach and `browserMcpLocalOnly`, which limit this desktop's pane.
  The desktop's one seam is the list of keys a host keeps
  (`HOST_WORKSPACE_KEYS`, `core/src/types.ts`) and two functions in
  `shared/host/records`: `settingsWithHost` lays a host's values over the device's and
  `splitSettingsPatch` sends each half where it is kept; main's store refuses
  a host key. Settings shows the host's on the pages with the computer
  picker, for the computer picked, and one out of reach as Unknown. On the first
  connect after the host came to keep them, the values this device had for
  them in `desktop.db` were carried to its local host once
  (`main/host/workspace.ts`, marked by `hostSettingsCarriedAt`); a host on
  another computer keeps what it holds. A plain terminal opens in the shell
  its request names, else its host's `terminalShell`, else the first shell
  the host finds.
- The host owns process lifetime. Every session's and plain terminal's pty and
  process tree is held by the session keeper (`floti keeper`,
  `crates/host/src/keeper`), a process the host starts outside its own tie,
  which holds nothing else: a host that crashes, panics or is killed takes no
  session with it, and the next host takes them back under the same ids, with
  their agent tools and the device that started each. A keeper that dies ends
  what it holds, and the host offers those sessions back. Only a deliberate
  stop ends the keeper. Quitting a client ends the sessions it started only
  where its setting for that host says so; a crash ends nothing; stopping the
  host ends every session. The plain terminals a computer opened go the way of
  its sessions when its Floti quits: ended with them, or kept with them. One a
  phone opened runs until it is closed or its shell exits.
  Every client can list, join and close every plain terminal (`pterm:list`,
  `server/features/terminals.rs`): its folder, shell, title, start, the device
  that opened it, the programs its shell runs, read from the process table
  only while a client is subscribed, and what its program reports about itself. The desktop lists them in the sessions
  tree and names a terminal's panel by what runs in it (`app/plainTerminals.ts`).
  A host that starts anew uses its ids again, so a terminal is known by its id
  and its start together: a panel is saved with both and joins its terminal again
  at the next start, or goes when the host no longer has it. After a reconnect
  a shell is carried on once the host's list has it, and is lost otherwise, as
  on a host that cannot list its terminals (`app/host/terminals.ts`). A
  project's page opens its terminal in a panel, so closing the page ends nothing.
  Closing its panel leaves it running, whoever opened it.
  Floti's setting is `quitSessions`, kept in `desktop.db` keyed by host
  (this PC's is `local`, End when absent; a remote host's is its id, Keep when
  absent). Quitting with sessions it would end asks first: End sessions and quit, Quit and
  keep sessions running (this quit only, never written to the setting), or Cancel.
  A quit is held until every host has been told, so a reopen in that wait
  (macOS's `activate`) opens no window in the quitting process; Floti calls
  `app.relaunch()` as the quit finishes and a fresh Floti starts once the old
  one has exited (`main/reopen.ts`). Floti never stops the host on its own,
  except to restart an older local host onto a floti that speaks its
  protocol, whose keeper carries the sessions over: its deliberate quit sends `host:quit`
  and lets go, only Settings' Stop host (after saying how many sessions it
  ends) sends `host:stop`, `floti restart` restarts it when the user or an agent
  of theirs asks ([PACKAGING.md](PACKAGING.md#floti-restart)), and a host
  Floti started (`floti host --desktop`)
  exits by itself once it runs nothing, no client is attached and it is not to
  be reached from anywhere (`reachAnywhere`). Installing
  the desktop app stops no host: the installed app runs floti from the user's
  own folder, outside its install (`floti install-self`, PACKAGING.md's
  "floti in your own folder"), and a running copy there is renamed aside, so
  the old host runs on until the new desktop reaches it. A host that refuses
  the desktop's `hello` as older (`update: 'host'`) is restarted onto the
  floti the desktop runs, with no question, inside main's connect
  (`connectUpdatingLocalHost` in `main/host/launcher.ts`), once `floti
  version` there says it speaks a protocol the `hello` is accepted by
  (`hostUpdatePlan` in `@floti/core`); the keeper hands its sessions to the
  new host. A host that welcomes the desktop on an accepted protocol but runs
  an older floti than the desktop is restarted the same way in the same
  connect, only onto the desktop's own release (whose keeper link the
  desktop was built with) and only once the host answers `restartAsk`,
  within `RESTART_ASK_DEADLINE_MS`, naming a keeper on that link, which
  carries every session and plain terminal over
  (`welcomedHostUpdatePlan`); otherwise it keeps running, the reason goes to
  main.log and Settings › Computers & phones keeps offering Restart host to update. A
  restart that fails leaves the connect on whichever host answers, and that
  floti is not restarted onto again in the run. Hosts on other computers are
  never restarted this way. A host that is ending stops answering on its socket before it
  lets go of its data folder, so the desktop waits for that too (`floti
  wait-host-exit`), after a restart and whenever a host it starts finds the
  folders held, and then starts one more host, not one per try. At most one such restart runs per connect, and a floti that
  cannot serve is never restarted onto: the refusal names it instead. Every
  read the window makes waits on that connect, so none fails while the host
  restarts. Restart host to update, the same restart on the user's click,
  applies the same check. Main publishes each step of the connect
  (preparing, connecting, starting, updating, ready, refused, unreachable)
  on the client-only `hostLink:step`, answers the one under way on
  `hostLink:currentStep`, and the window keeps it in one store
  (`renderer/src/app/host/localHostStep.ts`). Until the window's layout
  arrives, the main area shows those steps in place of empty panels
  (`StartupSteps`), stepping aside while the host cannot be used, when
  an empty layout shows a wait (`StartupWaiting`) instead of the welcome page. A local host that refuses the
  desktop and was not updated, or that cannot be reached, is said once: the
  window's one notice (`HostNotice` in the banner slot, read from
  `localHostUsable.ts`) gives the sentence and the action as a button (Try
  again, or Update Floti for a host newer than the desktop), and the
  sidebar and the restore offer say they wait for the host. The window's
  reads wait rather than fail: main answers a page's `hostLink:open` only
  once its own link has a host (`HostLink.usable`), main's link tries a failed
  connect again on its own backoff (`retryFailedConnects`), and only that
  retry or the notice's Try again (`hostLink:reconnect`) connects again, so a
  waiting window starts no connect and no `floti host` of its own. Reads that
  answer with what Floti keeps itself (its own settings, its build) answer
  without the host meanwhile, and what a person starts (a launch, a write, a
  restore) fails at once with one short sentence pointing at the notice
  (`connectionForAction`). The restore offer stays while it waits. A remote host keeps its own state in its tree
  header. An update of floti on another host runs
  `floti update` there where that floti has it (over the host's connection
  with `update:install`, or over its login), which relaunches the host
  through the keeper, so it ends no session the new host takes back
  ([PACKAGING.md](PACKAGING.md#installing-floti-on-a-hosts-computer)). An
  update that installs over an older floti on another host,
  and the one install over a Floti whose host ran from inside its install
  folder, stop the host through `floti update-stop --stop`
  (`crates/host/src/update_stop.rs`), asked first when it would end sessions,
  and their rows stay running, so the next host offers them back. `floti
  update` (`crates/host/src/update`) replaces the floti binary, then the
  desktop app where it is older once it has quit, each only after its
  download has passed its signature and SHA-256 checks
  ([PACKAGING.md](PACKAGING.md#floti-update)), and asks the host on this
  computer to start the new floti in its place; it asks the person nothing.
  The host updates floti by itself too, at most once a day while its
  `updateCheck` setting is on, but not while the desktop app on this
  computer is older than the new floti: a host on a newer protocol would
  refuse it. Either way the host relaunches without ending
  a session: it lets go of its keeper, starts the new floti in its place
  (`exec` on macOS and Linux, a new process on Windows that waits for the old
  one to end) and exits, and the new host takes the keeper back, or, when it
  does not speak the keeper's link version, ends it and offers its sessions
  back where they were ([PACKAGING.md](PACKAGING.md#the-handover)). When the
  connection ends without a stop or a quit, the window keeps each session's
  screen, dimmed with input off, and Floti starts a new host if a desktop
  started the one that died, then reconnects. The new host's list decides
  each: a session or shell it still runs is carried again from its redraw, and
  nothing is resumed. A session the window held running that the list no
  longer names is asked after (`session:endings`, protocol 4.1), and told as
  its row says it ended: exited or stopped meanwhile, or lost. A host before
  4.1 cannot say, and such a session reads as lost. One lost, or that is lost
  while it stays (its keeper died), comes back through the host's restore
  offer, which the window asks for again then; a lost shell, as a new shell in
  its folder.
- The host stops on the OS's stop requests (`StopSignals`,
  `crates/host/src/platform/startup`). Ctrl+C, and on macOS and Linux
  SIGHUP, are a plain stop, which records every session as stopped by Floti;
  `floti host` run in a Windows terminal also stops so on Ctrl+Break and its
  console closing. On macOS and Linux SIGTERM is the service manager stopping
  the host (`launchctl bootout`, `systemctl --user stop`, whoever ran them),
  and the host lets go of its keeper as for a restart: the keeper runs in a
  session and process group of its own (`prepare_orphan_root`), so launchd's
  kill of the job's process group misses it, and the unit's
  `KillMode=process` signals the host alone, so every session runs on for
  the next host to take back. A stop for good is asked of the host itself
  (`host:stop`), as Settings' Stop host and `floti uninstall` ask it. Windows tells a process that has loaded user32, as
  floti has, that the user is signing out, the computer is shutting down or
  Restart Manager is closing it only through its top-level windows, never
  with the console's logoff and shutdown events, and it ends processes from
  the highest shutdown level to the lowest, in no set order within one level,
  where every process starts at 0x280. So every Windows host, with or without
  a console or `--desktop`, asks for the top of the applications' range
  (0x3FF, `SetProcessShutdownParameters`), so it is told before its keeper
  and its sessions' processes are ended, and keeps a hidden top-level window
  of its own (class `FlotiHostEndSession`, `end_session_windows.rs`) on a
  thread of its own from its start to the end of its stop. It answers
  `WM_QUERYENDSESSION` yes at once, so it never holds up a sign-out. On
  `WM_ENDSESSION` for a session that ends it sets a shutdown block reason
  ("Floti is saving its sessions") and stops the host as for an update: the
  records freeze first, so no session Windows kills is recorded as exited,
  every row is left running, and the next start offers each session for
  restore once. It returns only once `run_host` says the stop is over
  (`HostStopped`), or after 20 s: once it returns, Windows may end the
  process at any moment. The notification area's window is not used for
  this: it exists only for a host a desktop started. A host started over SSH
  runs in a non-interactive window station and may get no `WM_ENDSESSION`;
  there it is simply ended, as before, and whether a session is offered for
  restore depends on the order Windows ends things in.

## First run

A first start is one with no data folder: the open that creates `desktop.db`
(`settleWalkthrough` in core) writes the `walkthrough` setting at step 1. A
database that was there before has its migrations applied already, so it
opens the shell. `walkthrough` is the step (1 to 5) and the workspace step 4 chose, kept in `desktop.db` on this device; null
means it is not showing.

- Steps 1 to 4 run in a setup window of their own, before the shell exists:
  main opens it instead of the shell whenever the step is 1 to 4
  (`openSetup` in `main/index.ts`). It is the shell's page with
  `?window=setup` (`app/main.tsx` renders `setup/SetupWindow.tsx`), so it has
  the same preload, navigation guards and IPC boundary, and its own
  connection to the host (`isFlotiPage` names it).
- The setup window writes the step on every move. Once step 4 makes or
  chooses a workspace, is skipped, or setup is skipped on step 1, it stamps
  `setup:complete` on the host and asks main for `walkthrough:openShell`:
  main opens the shell (or brings the open one forward with the settings the
  setup window wrote) and only then closes the setup window, so the app is
  never left with no window.
- Step 5, the last, runs in the shell's main area
  (`setup/ShellWalkthrough.tsx`), with the workspace selected in the sidebar.
  Continue or Skip sets `walkthrough` to null and leaves the shell on its home
  screen, the main area with nothing open, with that workspace still selected
  until something opens. The walkthrough starts no session; the first one starts
  the way every later one does.
- Closing either window leaves the step where it was, so the next start
  resumes there. Settings > Keyboard's Show walkthrough sends
  `walkthrough:open`: main writes step 1 and opens the setup window beside
  the shell.
- The agents step lists every agent the host has an adapter for, in its
  order (Claude Code first, the default), from each backend's own check
  (`setup:status`), which decides a sign-in from its artefacts existing and
  never opens one; Unknown stays Unknown. A version outside a backend's
  tested range is marked and still launches. A Not installed row offers its
  install line where Floti knows one, and Locate…, which is Settings'
  `setup:locateBackend` for that agent: the picker, the host's check of the
  picked file, and the program kept in `backendPaths` only when it passes.
  A settings write names only the agents whose program it changes (`null`
  clears one); the window's host bridge lays that over the host's map as read
  for the write (`settingsPatchOver`), so a stale window drops no other
  agent's program.
  Settings > Programs and the version banner read the same answer; a host on
  another computer answers with its own agents. A file that
  fails leaves the row Not installed with the host's sentence under it. The
  host step writes this PC's `quitSessions` and opens the
  add-a-host dialog as Settings does.

## Hosts on other computers

- A host on another computer is reached by main through `floti bridge`,
  over the user's own `ssh -o BatchMode=yes <target>`, the command they
  gave, or `wsl.exe -d <distro>` (on this PC, or through ssh to a Windows
  host), one link per host and one page link per host for each window
  (`hostLink:open` names it). A first connection runs alone, since it pins the
  host's key. Once a key is pinned, main starts the window's bridge as its own
  starts (`PageLinks.prepare`) and hands it over when its own is welcomed, so
  the window waits for one login; when main's fails, that bridge ends with it
  and only main's failure is shown. A window's connection that ends
  while main's stays up is made again by the window (`remoteHosts.ts`), with
  the same waits. Floti adds no ssh option, never skips a
  host-key check, reads or writes nothing under `~/.ssh` and holds no SSH
  secret: a transport that needs a password or a key accepted fails with its
  last line, and the fix is `ssh <target>` in a terminal. A window's page
  link to a host on another computer declares `desktop` as its link to this
  PC's does, so a session there opens that host's views in the window
  attached to it (`desktop_open`). Adding a host is
  connecting to it: the first connection pins the key it proves, and
  nothing is approved or typed on the host. A drop ends nothing there;
  Remove ends the link and removes the host's client folder, and ends
  nothing on the host.
- When the computer wakes, its screen is unlocked (`powerMonitor`
  `resume` and `unlock-screen`) or its network addresses change
  (`network-watch.ts`, which reads them every 2 s), main asks each connected host `host:ping`
  over its own link, one check per connection at a time (`remote.ts`). Any
  answer within 3 s, a refusal included, leaves the link alone. With none,
  the transport died while the computer slept, which ssh can take minutes to
  notice: main ends that host's page bridges, telling each page at once that
  its connection ended without a stop, lets go of its own connection, ends
  each of those bridges with every process it started on this computer
  (`treeKill`, so a ProxyCommand under ssh goes too; the host is on the
  other end and is never one), and reconnects as after any drop, so the host shows as reconnecting until it
  is back. A host already waiting to try again tries at once, and a try in
  flight is ended with its processes and made again. Between tries main waits
  at most 15 s (`shared/host/reconnect.ts`). Main's log numbers the hosts and
  says how long each step of a connection took, naming no host, user or
  address. Nothing is added to the transport and nothing branches on the OS.
- The link starts nothing itself. `floti connect`, which the transport runs
  on the host's computer, starts the host there when none answers, as the
  OS's startup rule says (`HostStartup::on_connect` in
  `platform/startup`): on Windows always, since nothing starts a host there
  at sign-in; in a WSL distro whose setup recorded it (`start-on-connect`),
  where no systemd runs; on macOS and Linux otherwise never, since the host
  starts at sign-in. On Windows the host it starts runs detached, out of the
  login's job (`start_detached`), with `SSH_CONNECTION`, `SSH_CLIENT` and
  `SSH_TTY` taken out of its environment, so OpenSSH closing the login ends
  neither the host nor its keeper, and nothing the host starts looks like an
  SSH login. A login whose job would not let it go starts none and says so.
  OpenSSH runs a login in session 0, with no desktop, so nothing such a host
  runs shows a window there; Floti opened at the desktop connects to it as
  to any host. While the user has a desktop session there, `floti connect`
  starts the host in it instead, not elevated, through a Task Scheduler task
  with no trigger that it deletes once the host answers
  (`platform/startup/at_desktop.rs`); the host has the desktop session's
  environment. When none comes up there, an elevated login starts none and
  says to open Floti on that PC, and any other starts it itself. An
  administrator's login gets the full, elevated token, so with nobody signed
  in it starts an elevated host, whose pipes and owner-only files carry a
  Medium integrity label (`UserOnlyDescriptor`), so the same user's desktop
  client, at Medium, is served by it.

## The phone app

`packages/mobile` is a client like the desktop, for a phone. Its parts, from the
host up:

- `crates/mobile-core` is its SSH client and its half of the protocol. It goes
  to a host over SSH or, added by a code, by the host's own door, and makes
  one connection, once, and never tries again by itself, but to carry an answer
  given in a notification (`push::sending`).
- `crates/push-open` opens a notification's sealed message. It is apart from the
  core for an iPhone's notification extension, a process with 24 MB for all it
  does, which links it alone and calls its one C function
  (`include/floti_push_open.h`).
- `src/runtime` is plain TypeScript with no React, React Native or core in it;
  the core, the clock, the phone's network and its storage are passed in
  (`ports.ts`), so its rules are tested by stepping a clock. One `HostRuntime`
  for each host owns its connection and everything asked through it. The
  screens read its stores and never call the core.
- A slow link carries one thing after another, so `channels.ts` asks in turn:
  what the session list is made of and, right behind it, the chat on show; once
  the list has come, what else the page on show follows, then the chats of the
  pages beside it, and last what the page on show does not use.
- A connection is slow while something still comes by it, and dead once it is
  silent. Every limit on one counts how long nothing has come (`heard.rs` in the
  core, `Link.quiet` in the runtime), with 90 s at most until the welcome.
- What the phone and the host say after `welcome` is compressed where both can
  (`frame.rs` in `floti-protocol`), each message by itself. `floti bridge` asks
  for the same towards a host on another computer; on one computer nothing is.
- `src/native` is what is passed in: the core, the OS's secure storage, files,
  and the phone's network and app state.
- `timings.ts` and `openings.ts` time each connection, and each chat the user
  opens from the tap until its rows are drawn or they leave it, for a user who
  made the folder `phone-timings` in the host's data folder by hand, which Floti
  never does. The core says when the very message that brought a chat came, its
  first bytes and its last, and its size, and the host how long it took with it
  (`tookMs`). The phone asks the host once on each connection whether the folder
  is there, and sends nothing until it said yes. The host says so again each time
  it is sent some, and after a no the phone drops what waits. At most 100 timings
  wait, in memory, and they go together, each with how long ago it was, once the
  list has come, no chat is on its way or being opened and nothing the app asked
  for is unanswered. What fails goes once more with the next, and the user sees
  none of it. The host writes each as a line of `phone-timings/<date>.jsonl`
  (`server/features/timings.rs`), with when it was, the host's version and the
  client's protocol version, and at 50 MB keeps no more. It answers before it has
  written them, and Floti sends them nowhere.
- `modules/push` is Android's notifications, in Kotlin, and `src/notify` their
  switch.
- `src/pages` and `modules/local-page` open a session's server in the phone's
  browser.

A connection that ends is made again at once if it had lasted, then after 1 s
doubling to 30 s. Another network, or the app coming to the front, tries at
once, and nothing is tried while the app is behind. Coming to the front with a
connection from before, the app asks it whether it still answers and, 250 ms
later or at once after 30 s away, begins a new one beside it: the first good
one is kept. What only the user can put right (a refused key, a changed host
key, no floti there, versions that do not match) waits for the user. A changed host key is never accepted in
the app: the host is removed and added again.

A localhost link in a chat or a terminal opens the server on the host's
computer. The core asks the host for that port of every running session at once,
the one the link is in first, then its session tree, then the rest, and takes the
first that listens (`ports.rs`). It then listens on the phone's `127.0.0.1`, at
the same port number where that is free, and carries each connection as a
`sessions:port` stream on the newest connection to the host, so an open page
outlives a reconnect. It is in the core, as JavaScript's timers stop behind
another app; the waits between a host's reconnects are the core's too
(`wait.rs`). On Android the browser is a Custom Tab that binds to a service of
the app's (`Held.kt`) while its page is in sight or in Chrome's small window: the
process is not frozen. While the page is in sight, as the browser tells it, the
app counts as in front, so a lost connection is made again. `src/pages` closes
the port once the user has closed the page, or is back in the app with no small
window of it, and when the session has ended or the host was removed; the core
closes it by itself after ten minutes with no connection. Only the link's own
port is carried.

Notifications need nothing of Floti's to run. While the switch is on, the app
tells every host, on each connection, the address the phone's push service gave
it and a public key made for messages alone (`push:register`), and with it off,
that there is none. The host seals each message for that key and sends it
through the relay. Google's `FirebaseMessagingService` starts the process, if
none runs, and hands the bytes to the core over a few JNI functions, with no
JavaScript: `floti_push_open::open` finds the host that sealed them by its pinned
key and drops what was seen before (`marks.rs`), and `Shown.kt` posts what is
left. An iPhone shows something for every message that wakes its extension, so
there `open_or_newest` answers one seen before with the newest in its place,
marked silent. The app and the extension are two processes with one file of
marks, under a lock held only while it is read and written.
With the app in front nothing is posted but what an agent wrote to its user
(`PushKind::Message`), and that not on its session's own page. It has a place of
its own beside the session's other notification, which `gone` leaves. A host that ran anew does not take back
what it told before, so on each connection the app holds what is shown against
the host's sessions. Firebase is started by the app with the
values in `GoogleProject.kt`, and only once the switch is on; a build with those
empty says that push is not set up.

The app says `client:used` to each host once when it comes to the front, and the
core as it carries an answer: a host tells phones of its sessions only while the
user is at one.

A reply, Allow, Deny or a lower level for the session is kept sealed and carried by an expedited job
(`Answers.kt`), which may outlive the process. The core sends it over the
connection the app has open (`registry`), and over one of its own where there is
none; it starts no host. A reply carries an id, so it can be tried again and is
taken once. An answer to a prompt is sent once. How it went is said in the
notification, and a reply that did not get there waits in the session's box.

A computer has up to two ways to it (`ways` in the core): the address the user
gave, and, where its host says one on `route:state`, the address it is reached
by from anywhere. The first has a second to itself; then the other is tried
beside it, and whichever comes first to the SSH server with the pinned key is
the connection. Where neither gets there, what the user's address came to is
what is said. Nothing above that knows which it was, but for the computer's
page, which says Direct or Through a relay. The app learns the address on any
connection, keeps it with the pinned keys, and forgets it when the host says it
is off or the user gives the computer another address.

What is followed is subscribed again on each new connection, from a fresh
snapshot, and an open stream is opened again. A request is sent once and never
again. A host's sessions are live only once the connection there is has given
their list; until then, and while the host is away, they are dimmed, as they last
were, with the time.

A host's plain terminals are followed the same way (`pterm:list`), whichever
device opened them, and one started on the phone runs until it is closed or its
shell exits. A host that starts anew uses their numbers again, so the phone knows
one by its number and its start together, and neither shows nor types into a
number until the connection there is has listed it.

Hosts, their pinned keys and the phone's device key are in the OS's secure
storage, and the SSH key is in its keystore. Each host's last session list is a
file only the app can read, without what a session was waiting on, and what the
user started last there is another, which fills in the next start. No
conversation or terminal output is written to the phone.

## Reaching a computer from anywhere

`crates/route` holds both ends, on iroh, with system DNS and no address
publishing, port mapping or metrics. `crates/host/src/route` is the host's:

- With the host's `reachAnywhere` on it opens one endpoint, with a key it keeps,
  and joins a relay: the nearest of iroh's public ones, all of which it contacts
  to find that out, or the user's own (`reachRelay`). An
  address names every relay the host may use, so a host that moves to another is
  still found. The two ends meet at the relay and go on directly where a way is
  found, without the connection noticing.
- A connection carries one stream, and names what it is for (its ALPN). For SSH
  (`floti/ssh/1`) that is the address's secret, then SSH. The host answers the
  secret once this computer's SSH server has taken the connection at
  `reachSshPort`.
- For the host itself (`floti/host/1`) it is one byte, with the secret of a code
  where the phone has one, then the protocol as on the local socket, the Noise
  handshake first. The route hands the stream to the server (`Door` in
  `route/door.rs`), which serves it as any other connection from another
  computer once the phone's key is let in. Until then the route's limits on
  callers hold. A refusal is said by the code the connection is closed with
  (`HostWire`).
- A phone that has been there before puts `hello` and its first asks in the first
  Noise message (`floti-protocol`'s `early`, protocol 4.47), where the host's
  last welcome named the capability `early`. The answers come with the welcome,
  and the core gives them to the app as it asks (`Router::ask_early`). The host
  attaches the phone only after its next message, as the first may be a copy
  (`Connection::proves`).
- The app keeps the endpoint that led to a host's door last (`Kept` in
  `crates/route`). The host gave it a ticket, with which that first message goes
  along with QUIC's first packet. A host that was started again does not know the
  ticket, and is told the same once the handshake is through. While no connection
  uses the endpoint it is taken from its relays, so that after a minute it sends
  nothing. If it leads nowhere within 500 ms, a new one is tried beside it. It is
  let go when the host is removed or gets another door (`door_let_go`).
- What must hold on both is in SECURITY.md.
- A lost relay, another network and a computer that slept are iroh's to recover
  from; an endpoint that could not be opened is tried again every 15 s.
- The phone keeps which relay led to a host last, which is no secret, and dials
  it first. The others come in once it is late or fails. Beside that relay it
  tries the computer's own addresses it was reached at before, so on the same
  network it is there at once and with no relay. An old one costs nothing. A
  host the route led to last has the route tried at once, beside its plain
  address.
- An end that falls silent is let go after 30 s by the other. On a phone whose
  processor sleeps longer than that, the watch's next wake finds the connection
  dead and makes another, as for any lost one. Nothing is kept awake for the
  heartbeat iroh sends every 5 s on an open connection.
- A host the app started stays while it is on, with nobody attached. On Windows
  nothing starts a host at sign-in, so after a restart the computer is reached
  again once Floti was opened there.

## Sharing web pages

`crates/host/src/server/features/shares` gives the servers sessions run an
address on the user's tailnet, `https://<computer>.<tailnet>.ts.net:<port>`,
while the host's `sharePages` setting is on. The rules are in
[SECURITY.md](SECURITY.md#sharing-web-pages).

- Every 4 s, and at a session's end and each ask, it takes one
  processes-and-ports pass, asks each server it has not asked what it is
  (`page.rs`), ends the shares of servers that are gone and shares what is to be
  shared (`book.rs`). A server is asked once; one that did not answer yet, three
  times. What waits, a server's answer or a command of the sharer's, runs beside
  the looks. With the setting off none of this runs.
- It talks to a `Sharer`. Tailscale is the one there is (`tailscale.rs`), found on
  `PATH` or where its installers put it, or named by `FLOTI_TAILSCALE`. A share is
  one `tailscale serve --https=<port> http://<loopback>:<port>`
  (`https+insecure://` for a server that speaks TLS) in the foreground, tied to
  the host, and counts once `serve status --json` lists it: the command can exit
  well having shared nothing.
- A server on loopback keeps its port in its address. One that listens past
  loopback gets its port plus 10000, or the next one nothing listens on by the
  same pass: `serve` on its own
  port would take that port from whoever opens it over the tailnet now.
- A public link is a second share of the same server, with its own command,
  `tailscale funnel --yes --https=<port> <target>`, address and stop, and counts
  once `serve status --json` lists it with `AllowFunnel`. Tailscale has three
  ports for them, 443, 8443 and 10000: the first that is free is taken. Whether
  they are allowed is read from the computer's capabilities in `status --json`
  at each ask; where they are not, the command names the page that allows them
  and waits, so it is run once for that page, with a loopback port the host holds
  and answers nothing on as its target, and ended. An ask that fails or whose link ends is over: it is not tried again.
- `shares:state` is what is shared and what could be, whole on every change, and
  why nothing can be. `shares:ask` shares a port or stops, by the link `public` says;
  a stop that says neither ends both. A stop of the one on the tailnet holds for that
  port while its session runs, through a restart of the server or the host
  (`shares.stopped.json` in the host's data folder). What was asked for lasts as
  long as the server and the host. A share names its source
  and its scope, each one kind of several to come.
- Servers check the name they are asked by. Vite answers under the computer's
  name with hot reload, by the variable sessions start with, unless the user has
  set that variable. webpack-dev-server
  needs the name in `allowedHosts`, and Next.js serves the page but needs it in
  `allowedDevOrigins` for hot reload. One that refuses is said to, not shared.

### Links to plugins' pages

- The plugin pages a session is about are told on `session:links` (protocol
  4.44), keyed by session (`server/features/links.rs`): those plugins' tools left in it
  and in every session below it (`server/features/family.rs`), running or ended,
  each page once with the child it was linked in last. A snapshot has the list,
  500 at most, and each event only what changed.
- They are kept in `session_links` by the session's `thread`, so they are there
  after a restart, a restore and a resume, the 50 linked last for each session. Those of a
  plugin that is off or gone, or to a tab its manifest lacks, stay in the store and in no list.
- `session:takeLink` takes one away from one session's list alone
  (`session_links_taken`), until it is linked again.
- A client opens one through what `floti.tabs.open` ends in, and finds a page's
  words in the chat as it draws a text (`packages/core/src/chat/links.ts`).

### Sharing an artifact

- `artifacts:share` gives an artifact a link on the tailnet, a public one or
  both, or stops one or both. The links are in the store (`artifact_links`), and
  what is up follows them: the book makes them again at a start and once the
  setting is on again. A stop takes the row away, with the setting off too. A
  public link an agent asks for gets its row only once it is up, and loses it if
  the call ends before its answer (`TakenBack` in `features/shares/mod.rs`).
- One share for each reach serves every artifact linked there
  (`features/shares/pages.rs`), and leads to a listener of the host's own
  (`features/artifacts/serve.rs`). An address is `/<id>/` below it, and shows the
  newest version.
- The tailnet's port is 7440, or the first free one after it; the public one is
  the first free of Tailscale's three. A port stays the same while anything is
  linked there, and no server of a session is given it meanwhile. While another
  program has it the links say so, and come back once it is free.
- `shares:state` has them in `artifacts`, apart from the servers in `shares`, so
  a client that does not know them reads the rest as it did.

## Speech dictation

`crates/host/src/speech` turns what is said to a client into text on the host's
own computer, over `speech:*` (`server/features/speech.rs`).

- `pieces.rs` names what is downloaded: the engine, for each kind of computer it
  is built for, and the model's files. A computer with no engine there is told
  as `unavailable`, and nothing is downloaded to it.
- With the host's `speech` setting on, `service.rs` brings (through
  `downloads.rs`) what is missing, on a thread of its own, into
  `speech/files-<hash of the files>/` in the data folder (`sets.rs`). Each file
  comes in as `<name>.<hash>.part`, goes on where it broke off, and is renamed
  into place once its SHA-256 is right; `pieces.json` lists what is in place. It
  asks for the room on the disk first. When an engine ends before it has loaded
  the model, the files are hashed, once until Speech dictation is turned off and
  on again, and a damaged one is downloaded again. Turned off, it stops, and what
  came stays unless `speech:turnOff` says to remove it.
- A Floti that names other files brings them by itself, and dictation goes on
  with the files the Floti before it named (`SpeechFrom::earlier`, straight in
  `speech/`) until the new are whole. As each set has a folder of its own, one of
  them is whole at every moment, and a start without a network has it to dictate
  with. The change of engines waits until nobody talks, and who begins to talk in
  that moment waits for it (`Talks::pause`). Only then the old files go. While
  dictation is off they go as the host starts, if the new are whole. Those of a
  cleanup that had a model of its own go either way (`earlier.rs`), by a list of
  their names.
- After that the engine lays its models out for this computer, once, in
  `packed-<hash of the files>-<number>` beside them (`floti-speech-engine pack`),
  at the lowest priority and only while nobody talks: it is ended when somebody
  begins, and started again once nobody has talked for 30 seconds. Each time has
  a new name, as the engine writes only where nothing is. An engine is given the
  newest that is whole, and says itself whether it fits. The host removes the
  others by their names, while no engine runs, and what an ended `pack` left
  (`<name>.<process id>-<number>.new`) once that has exited (`packed.rs`). Without
  one, dictation starts more slowly and takes more memory; where it cannot be made
  that is logged, and tried again after the next start of the host.
- The engine is a program of its own, so its memory (up to 0.8 GB, and
  under half of that with the models laid out) goes with it
  and a crash of it takes only the text it was at. It is started when somebody
  begins to talk, in a tree tied to the host, and ended after 5 minutes without
  use. The host and it speak in frames over its standard input and output,
  which `crates/speech-engine` defines.
- The engine is that crate's program, built only with its `model` feature:
  Parakeet and a tagger that marks words, run by ONNX Runtime, which is linked
  into it. One thread reads the frames and looks at the sound while another
  loads the models, hears and marks. Half a second into a pause it hears all
  that was said since the last piece, so the text is there when the user stops,
  and gives that up when the talk goes on. A piece is cut where it is quietest
  before it has 30 seconds, so the model's memory does not grow with the sound
  (`src/engine/ahead.rs`). On a computer slower than the user talks, the sound
  that waits does grow, up to the ten minutes a text may have. Faint sound is
  heard too, where its loudness goes up and down as talk does.
- `talks.rs` is one task that holds the recordings and the engine. The engine
  gets a recording's sound as it comes, four pieces ahead of what it has read at
  most, and one that reads nothing for a minute is ended. It is at one at a
  time; another client's waits in the host's memory.
- What was said is turned into what was meant by `crates/speech-cleanup`: rules,
  round the tags the engine gives each word of the text (`Talks::mark`). Only a
  text of four words or more that reads as English is cleaned up; any other
  stands as the speech model heard it. The fillers that
  `crates/speech-text` takes out stay in a text clearly in another language, where
  "er" and "um" are words. An engine that gives no tags, says
  nothing of its version or takes over a second leaves the rules to do it alone.
  `speech:finish` answers both texts, as `heard` and `text`.
- A client may still turn on `cleanup` and its setting, `speechCleanup`, which
  the clients of protocol 4.46 to 4.50 do. The host takes both, does nothing
  for them, and has no `cleanup` in its state.
- What the engine heard goes through `floti_speech_text::tidy` with the user's
  custom words (`speechWords`) and the names of the running sessions, the projects,
  the plugins, the files open in panels and the pages plugins linked. `tidy` also
  brings the names of the agents and tools Floti works with (`brought.rs`), met as
  closely as a custom word, after every other name, and only in a text that reads
  as English. One of them is not written over another's name: a word with a
  name's capital has to be within one letter, but for what the speech model is
  known to write for one.
- `samples.rs` keeps dictations, only while the user has made the folder
  `speech-samples` in the data folder by hand, which Floti never does. Whether it
  is there is asked as a dictation begins, and only then its sound is copied.
  Writing its two files is started as the answer is handed back, and nobody waits
  for them: `<time>-<id>.wav`, the sound as the engine got it, and then
  `<time>-<id>.json`, with what the engine wrote, that after the rules, what was
  answered, what the cleanup did, how long each part took, and the words,
  names and versions it was written with. One that was cancelled,
  lost or empty leaves nothing, but one finished just as its client goes may
  still be kept. No file is ever replaced, and at 5 GB no more are kept. Floti
  sends them nowhere.

- A client says in `speech:start` how its sound is written: as samples, or at a
  quarter of their size as IMA ADPCM, which the host turns back into samples
  (`adpcm.rs`) before the engine gets them. `test/speech/adpcm.json` holds both
  ends to the same bytes.

What the clients share is in `packages/core/src/speech`: `Talking`, which is one
microphone and one text at a time, `saying.ts`, which sends the pieces one
request after another and drops each as it is sent, and the ADPCM writer. A
client passes in its microphone, its host and its places.

On the desktop (`renderer/src/app/speech`) one `Talking` does the listening for
the whole app.

- A message box and a terminal each add themselves as a place (`useTalk`,
  `TerminalTalk`), and the words go to the place the listening began at, wherever
  the keyboard is by then. The box takes them at its cursor through its outbox;
  a terminal as a paste (`term.paste`), whose line breaks become spaces where the
  program has not asked for bracketed paste, so none of them runs a command. A
  place that goes ends the listening, and what was said is written down there.
- The words can come seconds after the talking. A place says what it was as the
  listening began (`mark`) and is given that back with them: a terminal pastes
  nothing when another run is in it, or its session waits on a question that was
  not there then. Words that go nowhere are kept in the window's memory, in the
  notice at the microphone and then in a toast, until the user copies or closes it.
- Where the cleanup changed the text, `speech:finish` answers both, as
  `heard` and `text`, and `packages/core/src/speech/marks.ts` tells what
  differs. A session's outbox keeps what to underline until the draft is changed
  or sent. A terminal shows nothing of it.
- The sound goes to the host of the computer the desktop runs on
  (`host/speech.ts`), wherever the session is. While that host says
  `unavailable`, or is away, there is no microphone anywhere.
- `microphone.ts` opens the microphone as listening begins and closes it as it
  ends. An audio worklet makes pieces of 100 ms, 16 kHz, one channel and 16 bit.
  The device setting `speechMicrophone` holds a microphone's name; one that is
  gone gives way to the system's. Cancelled at any point it is off at once, and
  one that is not open within 10 seconds is given up.
- The key (`speechKey`, Right Ctrl, on macOS Right Option) is caught in main
  (`main/speechKey.ts`), in the `before-input-event` of Floti's windows, and told
  on `speechKey:did`. A modifier alone is never kept from the page. Another key,
  a click or the wheel while it is down makes it a shortcut, and the listening is
  thrown away; nothing shows for the first 150 ms. Held for 400 ms or longer it
  listens until it is let go, shorter until the next press. A window that loses
  the keyboard while the key is down ends the listening, and a press while any
  other key is down is none. The window tells main
  where the key counts (`speechKey:now`): where a message box or a terminal has
  the keyboard, or anywhere while Floti listens.
- As the window that shows the place is minimized or hidden, and as the computer
  goes to sleep or is locked, main says so on the same channel and the listening
  ends and is written down. A window that another one covers goes on.

On the phone (`packages/mobile/src/speech`) there is a `Talking` for each host,
and the sound goes to the host of the session on show, as IMA ADPCM.

- A session's message box is a place while its page is on show, and its words go
  into the session's outbox, whatever became of the page. A host before 4.46
  cannot read the phone's sound, and there is no microphone in its boxes.
- `modules/microphone` opens the microphone, in Kotlin (`AudioRecord`) and Swift
  (`AVAudioEngine`), and closes it by itself, on the system's word and with no
  JavaScript, as the app goes behind, the phone is locked or a call comes in.
  What was said until then is written down. It closes too as the JavaScript is
  loaded again, and once five seconds of sound were not taken.
- The first press that would listen asks for the phone's microphone
  (`presses.ts`), and nothing before it does. A yes that comes once the user has
  gone on to something else begins nothing.
- The host holds a recording for its connection alone. While that is only silent
  the pieces wait in the phone's memory; once there is another, what was said is
  lost, and the box says so.

## Local models

`crates/host/src/local_models` runs the GGUF models already on the host's
computer for its sessions, with llama.cpp's server, and uses the model servers
the user runs. Clients are told of them on
`localModels:*` (`server/features/local_models.rs`); a launch names one as
`local/<id>`, on a backend whose `local_models` says it runs on them.

- `models.rs` finds the models, in the folders of Hugging Face, LM Studio and
  llama.cpp and in those the user added. `computer.rs` says which card is used
  and estimates what fits. Nothing is looked at before a client or a session
  asks.
- `program.rs` is llama.cpp itself. The one used is the user's own that they
  located (`localModelProgram`), else the `llama-server` on the `PATH`, each
  where it is new enough, else the publisher's build for the card, which is
  downloaded only when a user asks. A located one is run for its version as the
  setting is written (`server/features/workspace.rs`), and is kept as the
  program though a folder may be named. One that is gone later stays in the
  setting, and the state says it is `lost`. The build, and each of its files by size and
  SHA-256, is named there. It goes into a folder of Floti's own, `Floti
  llama.cpp` in one the user chose. Each unpacked build has a list of its files
  in it, which says when it is whole, and only those files are deleted.
  `downloads.rs` brings the files, as it does for Speech dictation.
- `server/router.rs` runs one server for the whole host, as a router with one
  model at a time (`--models-preset`, `--models-max 1`), on a loopback port and
  with a key of its own, in a tree tied to the host. The first request starts
  it, and one after a crash starts it again. `server/preset.rs` writes the file
  it reads its models from, with only what llama.cpp cannot work out by itself
  and the user's own options, which win. What has a field of its own on the page
  is not taken among the extra options.
- `preset_file.rs` reads a preset file the user has for llama.cpp's router
  (`localModelPreset`, else the one `LLAMA_ARG_MODELS_PRESET` names by its full
  path), as llama.cpp's own reader does, and never writes it. A section is for the
  model at its path, a relative one from the file's folder, or for one Floti
  found by its repository or file name. A model that only the file names is
  added. What counts is, in this order, what the user set in Floti for the model
  or the computer, its section, the file's `[*]`, and what Floti works out. Its
  options go through the check of the extra options; one that is not on that list
  is left out. It is read again once it changed, with a look, before each request
  and before each load, which waits for it for 10 seconds at most and then goes by
  what was read last. A loaded model that only the file named stays, with what it
  was loaded with, until it is unloaded or its own file is deleted, also when the
  preset file names it no more. One of a folder goes with it. A file is not used,
  and the state says why, when it is broken (with the line), is over 256 KB, gives
  a model more than 16 KB of options, is no plain file or is the one Floti writes
  for llama.cpp itself. What a model's context held is kept with a mark of the
  options it was loaded with, and counts only while it has those.
- A session reaches the models at `/local-models` on the agent tools' listener
  ([AGENT-TOOLS.md](AGENT-TOOLS.md#the-listener)), with its own token:
  `/v1/models`, `/v1/chat/completions` and `/v1/responses`. The list says what
  a program is told of each model, and `/v1/models/after/<version>` answers once
  it is another. `Composition`
  gives a launch the address and the token (`local_models`). Both hold for as
  long as the session does, a restart of the host included.
- `server/route.rs` answers. A streamed answer begins at once and says every 5
  seconds that it goes on, in the way the program counts as life, since programs
  give up after minutes of silence and a model can take longer to load. So a
  failure after that is an event of the stream. What one program needs changed
  on the way is done by its `Translator`, in that file.
- Codex's translator (`server/codex.rs`) makes a plain function of each tool an
  MCP server has, `<server>__<tool>`, and names a call of it back in the
  answer. It leaves out what llama.cpp cannot read: the tools a provider runs
  itself, encrypted reasoning and Codex's own notes. Pi needs none.
- `server/turns.rs` decides whose request goes to the model. A session's turn
  lasts until it has asked nothing for 15 seconds, so a tool between two
  requests costs no load. Until it is over llama.cpp is not deleted, nor told of
  other options. The user can unload the model whenever no request is being
  answered, and a turn that goes on loads it again. Whoever wants another model
  waits in the order they asked, and an answer is never cut off for one. A tool that
  takes longer than that can lose the model to a session that waits, and the
  next request loads it again: a parent waiting for its child would otherwise
  keep the child from its model for ever.
- `servers/` is the servers the user runs: Ollama, LM Studio and llama.cpp's
  own, looked for at their usual ports of this computer, and any that speaks
  OpenAI's chat completions at an address in `localModelServers`. They are
  asked with each look, all at once and apart from the look at the disk. Each has
  one time for its whole look, whatever is asked of it, and is told of as it
  answers, so one that stalls holds up none of the others. One the user added is
  in the state from then on, `looking` until it has answered. One at
  a usual port is told by an answer only that program gives, and anything else
  there is asked nothing more; Floti's own llama.cpp is passed over by its port.
  `answers.rs` reads what each says of its models, so many at the most, with ids
  and names of a bounded length. What it does not say is
  taken with care, and a model it says has no tools is left out.
- **Floti only asks a server of the user's.** It never starts, stops, loads,
  unloads or sets anything there. A model of one has the id `<server>/<its id>`,
  which no file's has. The server's part is its word at its usual port
  (`ollama`), else what tells its address from any other: `https:` where it is
  that, host, port and path (`servers::Place`). It needs no llama.cpp, and is given no turn, patience or
  estimate. A request for it is passed on word for word but for the model's
  name, after the checks and the `Translator` every request goes through. Its
  thinking is turned off by the level `none`, where a file's template has a
  switch of its own (`Thinking::by_effort`). Codex speaks only the Responses
  API: a model of a server known to lack it is not in its list, and a launch on
  one is refused.
- A model that LM Studio has both in its folder and in its running server is
  listed once, as the server's, where publisher, name and quantization leave no
  doubt (`servers::twins`). The file still runs for a session that names it.
- A development run with `--drive`, and every test, asks no real server:
  `FLOTI_MODEL_SERVER_PORTS` names other ports (`ollama=11500,lm-studio=1235`)
  or `none`.
- What a session waits for (its turn, the load, its message being read) and how
  far it is comes from the server's own events, and goes out with the session's
  activity as `doing` and `progress`.
- A model that stands still is given up: 15 minutes without loading further or
  reading, or 10 without a part of an answer (`Patience` in `server/mod.rs`).
  How long a load or an answer takes in all has no limit.
- The agent's own model picker lists them (`agent/local.rs`). Codex is told of
  every model at its launch (`Composition::local_model_list`), and so is
  OpenCode, on any model (`local_models_listed_at_launch`), as it reads its
  config once: one added later is in the next launch. Pi is told only
  of the one it runs on, and its extension asks for the others once it runs, on
  any model: a launch on the account waits for none of this. Pi and OpenCode
  know them by the provider `floti-local`. A `local/<id>` is Floti's only where it finds that
  model or the conversation's record says so (`Hosted::choose_model_to_run`), as
  Pi can have a provider called `local` of the user's.
- A conversation of Codex is of the account or of this computer
  for good, as Codex reopens none with another provider: Floti refuses that
  before it starts Codex. One of Pi or OpenCode goes from one to the other, in
  the program's own model picker too. A conversation is reopened on the local model its own
  record says it was on last, and one with no record yet on the one it was
  launched on, whatever its profile says by then. A model that is gone never
  becomes another: a new session on it is refused, Codex's conversation too, and
  Pi's and OpenCode's open on it, to be told so by their first request. An effort level the
  model has not becomes the nearest it has.
- A model stays loaded while a session it answered is open, and for the minutes
  its options say after that. Then the server is ended whole, which frees the
  memory for certain.

## Artifacts

`crates/host/src/server/features/artifacts` keeps the pages agents made: a page
with its files, by an id that stays the same, and every version published of it,
whatever becomes of the session, the project or the agent. The older
`content:artifact*` and `floti-artifact://` are HTML files opened from the Files
view and have nothing to do with it.

- What is said of them is in the store (`artifacts`, `artifact_versions`), their
  files in `artifacts/<id>/<number>/` under the data folder. A publish copies the
  files into a folder of its own, hashed as they are copied, moves it to its number
  and then writes the row. What a publish cut short left has no row, and the next
  start removes it. A version never changes but for its picture, which the first
  client that has drawn it sends.
- A publish takes an `.html` or `.md` file and the files it loads, followed through
  its style sheets, or a folder with an `index.html` without its dotfiles and
  `node_modules`: at most 2,000 files and 64 MB. The page may be
  in any folder. It refuses an agent's config and credentials, GitHub's sign-in, Floti's own data
  and config folders, what the session's rules deny reading, a link out of the page's
  folder and a folder with a `.git`. What the page names and does not have, loads from
  outside or is not given is answered with the version, which is kept all the same.
- Markdown is made into a page when it is published, with its source beside it, so
  a viewer shows HTML alone. Its cleaning lets a `<floti-chart>` through.
  `floti/page.css` and `floti/chart.js` are the host's own, written into each
  version that names them.
- `HEADERS` are what a page's files are served with everywhere, sent with each
  version's list of files. The policy allows its own files and inline script and
  style, on an opaque origin, with no network, form or frame; the files may be read
  from any origin, since a module script is asked for from that one.
- Agents read a page as text, a short one whole and a long one by its outline and
  then by section, and its source only when asked for, in parts.
- `artifacts:list` is every artifact, whole on every change; `artifacts:versions`,
  `artifacts:files`, `artifacts:file` (pieces of 4 MiB), `artifacts:picture` and
  `artifacts:delete` are asked of one.
- The desktop shows a page on `floti-page://a<id>[.<host's label>]/<version>/<file>`,
  an origin per host and artifact (`shared/artifacts/origin.ts`). Main answers
  it from the host the label names, over its own link to that host, with the
  headers that host sends (`main/artifacts`, `main/host/artifact-pages.ts`), so
  a remote host's artifact opens as this PC's does. The window reads lists,
  versions and pictures over its connection.
- An artifact's frame lives outside React (`ui/src/lib/artifactFrames.ts`),
  moved and parked as a plugin's is (`frameParking.ts`), so a page keeps its
  state while another session is on show and in another panel. It ends when another version
  takes its place, or once no arrangement holds the artifact (`useHeldFrames`).
- `ArtifactGrid` and `ArtifactView` (`packages/ui`) know nothing of panels;
  `ArtifactsPane` and `ArtifactPane` feed them. A panel follows the newest
  version until another is picked in it, or an agent publishes the next.
- A version's picture is a part of the window (`artifactView:capture`), taken
  once its page has loaded and settled with nothing drawn over it, and sent to
  the host, which keeps the first.
- Ask for changes is a turn for the session that made the version
  (`session:enqueue`): typed in when it runs, after a resume when it has ended,
  and into a session the launcher starts when its conversation is gone.
- An artifact's panel is written down as `{kind: 'content', shows: …}`, a kind every
  earlier build accepts and drops, since one it does not know has it refuse the
  whole layout (`StoredArtifact` in `panes.ts`).

## A phone added by a code

`crates/host/src/phones` keeps the phones that come by the host's own door, and
the codes that add them. The rules are in
[SECURITY.md](SECURITY.md#a-phone-added-by-a-code).

- `phones:code` answers a code as text and as the rows of modules of its QR code,
  made once by the host for the desktop to paint and `floti phone add` to print.
  It turns `reachAnywhere` on. `phones:codeEnd`, another `phones:code` or the end
  of the connection ends it. `floti-protocol`'s `phone_code` writes and reads the
  text, on both ends.
- `phones:state` is the list, whole on every change. A new phone is on it once it
  has said its name in its `hello`; one that comes with a code again is added
  again, with a new `addedAt`. `phones:remove` takes one off.
- The route's key outlives the setting being off and New address, which replaces
  only the secret for SSH, on the endpoint that is open. A phone that was added
  finds the host after either.

## Panels and groups

What is open beside a session, and the groups a person made, are the host's
(`features/panels.rs`, `panels:*` and `groups:*`, protocol 4.31), so every
device shows the same ones. Where a panel stands and what is on screen is each
device's own.

- A session has a lasting id, `thread` on its row: minted at its first launch
  and copied by the ledger to the row a restore or a resume goes on in, found by
  the conversation or, for one with none, by the row it is brought back from. A
  cleared conversation keeps it, no two sessions that run have the same, and a
  command has none. A panel names its owner, its maker and a session it shows by
  it, never by a row's id.
- Kept: files, web addresses, terminals, and a session kept
  beside another in no group by an earlier version (`panels`). A
  group's sessions are its panels of kind `session`, so a session is in as many
  groups as a person likes, and removing a group ends nothing.
- Never kept, because their own rows say it: the sessions and commands a
  session started (`parentId`), and its artifacts (`thread` on
  `artifacts:list`).
- Each device opens its own copy of a web page. The host keeps the address,
  without a name or password in it, and nothing of what the page holds.
- A terminal is named by its number and when it started, since a host that
  starts anew uses its numbers again. Its panels go when it ends, and at a start
  those of every terminal the keeper does not hold.
- `panels:list` names every group and every session that runs, those with no
  panels too. A session that ended is not in it and gets its panels back with
  its next row; a client leaves what it shows of an owner that is not named.

## Notifications sent to a phone

`crates/host/src/push` tells a phone that is not connected what its sessions
came to, through a relay (`pushRelay`) and the phone's push service.

- A phone registers with `push:register` on every connection. The host keeps
  one registration per device and forgets it after 60 days without another.
- How much is told of a session is its level: Every response (it finished, it
  needs its user, its agent's own messages), When I’m needed (all but that
  it finished) or Off. The user chooses it in the menu of the session's header or on a phone
  (`session:setNotify`), and it is on the session's row, so it is the same on
  every device and goes on with the conversation. While nobody chose one it
  follows the host's `notifyDefault`, and a session another session started then
  has When I’m needed in place of Every response. A lower level takes away
  what it leaves out.
- Each activity pass goes through `rules.rs`: a session that starts to wait
  needs its user, and one whose turn ends has finished once nothing it started
  runs any more: no task in the background, and no session or command under it.
  Where something runs on for 10 minutes after the turn's end, that is told then,
  once, as waiting on background work, and the end of it is not told.
  A turn that the end of one wakes the agent for ends as any other. One that crashes needs its user
  too, until its conversation runs again, but for a child, whose parent hears
  of it. What was already so when the host
  started is not told.
- Phones are told only while Floti was last used on one of them, or on nothing
  yet. Each device says so on `client:used`: a phone when the app comes to the
  front, a computer with a key, a press or the wheel in Floti's window while it
  is in front (`main/lastUse.ts`), at most once a minute. The host keeps the
  last device alone, in `push.phones`. While that is a computer nothing is told
  or held for later, but `gone` still is, and so is what the user asked an agent
  to notify them of (`asked`). `notifyFromComputer` has phones told either way.
- What an agent writes with `notify_user` is a message with a place of its own
  on the phone: only a later one takes it, and the user opening the session ends
  it. It goes to every registered phone, and a turn it was written in ends
  without another message.
- A session that waits is told of with its prompt, waited for up to 1.5 s; one
  that comes later follows as another message. One that finished is told of
  with its turn's last text from the agent's record, waited for up to 2 s.
- A phone with the session on its screen is not told.
- Once a session told of works again, has ended or was dealt with, `gone`
  follows, which takes the notification away. What was told is kept in memory: a
  host that starts again takes away nothing it told of before.
- `sender.rs` holds one queue. For one phone and session the newest message
  replaces one that waits, an agent's own only another of its own. A message is tried three times, no longer than ten
  minutes, and `410` from the relay forgets the phone. What must hold is in
  SECURITY.md.
- An answer given from a notification may be sent twice. `session:enqueue` with
  the same `once` queues one message and answers its id again.

## Arrangements and panels

- A window shows one session at a time as its **arrangement**: the session's
  panel and the panels opened beside it (`core/layout/arrangement`), side by side
  (`tiled`), or out in a window of its own (`floating`). It holds the
  arrangement of every session it has shown since it started, and one a host for
  what was opened with no session on show (`app/arrangements.ts`,
  `useArrangements`), and has one of them on show. Whatever is held is open:
  plugin frames, shells and web pages end by `held`, never by what is drawn.
  Terminals and streams are carried for the one on show and the eight used last
  (`KEPT_LIVE`); one that comes back after that is drawn from the host's screen.
  A panel that is out is drawn from what is held (`panelsOut`), so another
  session, a group or a page in Floti's window leaves it as it is.
  Drawing, focus and sizes read `onShow`. A panel's number is its own across all
  of them.
- A minimized panel is `aside` in its arrangement: held as the others are, drawn
  nowhere, and named in the strip under them. Beside it `homes` keeps the tree
  as it stood before (`core/layout/arrangement/home.ts`), by the panels' names,
  so that it goes back to its place and share whichever others were minimized
  since. Both are written with the arrangement; one written without `homes`
  opens, and what is in it goes back as a new panel would.
- No panel is drawn under its least size while another can be minimized
  (`app/panels/panelRoom.ts`): the one longest out of focus is. The strip's
  height is not theirs. This is done as an arrangement comes on show or its
  panels change, and not as the window is sized.
- A panel can stand in a window of its own. The window is `about:blank`, opened by
  Floti's page (`app/panels/panelWindows.ts`) under a name main gives it and
  takes back at the first use (`main/panelWindows.ts`), and Floti's page draws
  into it. It runs no script of its own and has no `window.desktop`.
  - What a panel shows is drawn into one element that the panel keeps
    (`app/panels/panelBody.tsx`). That element is what moves, between places in a
    window and between windows, so a draft, a terminal and a scroll go with it. A
    frame loads its page again in another window, as Chromium does with any.
  - A component's window is said by a context (`ui/src/lib/ownWindow.ts`). What
    observes, listens, measures or draws outside its own element takes it from
    `useOwnWindow`, or an element's from `windowOf`, and is made again as it
    changes: a menu or a dialog opens in the window of what opened it, and covers
    the web pages of that window only. A lint rule refuses the globals in
    `packages/ui`. A terminal is opened again in its new document
    (`followTerminals`), which `patches/` makes xterm follow.
  - A right click on text that nothing in the page answered opens the window's
    menu (`app/TextMenu.tsx`): the spelling of the word under it, then Cut, Copy,
    Paste and Select all. Main hears from Chromium what applies and does what is
    chosen as Chromium's own editing (`main/textMenu.ts`), so undo has it. The
    terminal, and the pages in frames, keep their own right click.
  - Main holds a window that somebody closes until its panel is out, for two
    seconds. The page navigating or crashing ends them all.
  - Floti's window is not slowed in the background while one is open: every timer
    and frame in them is its own.
  - There is no button for it yet: a development build has
    `panelWindow.out(id?)` and `panelWindow.back(id?)` on `window`.
- Every client sees every session in the host. Arrangements are kept per device,
  a row each in `desktop.db`'s `arrangements` table (`keptArrangements.ts`), and
  never reach the host. A row is kept by its owner, which outlives the session's row id (`ownerName` in
  `sessionOwners.ts`), so a session that comes back after a crash has its panels
  again. A layout in `paneLayout` is brought over once and left as it was
  (`core/layout/arrangement/fromTabs.ts`).
- A group is an arrangement with sessions of one computer side by side. Which
  sessions and panels it has is the host's (Panels and groups); where they stand
  is each device's, kept under `group:<id>` (`groupOwner`). `app/groups/sync.ts`
  brings the two together: a panel the host adds or takes away is added or taken
  away here, and one opened or closed here is told to the host. A web page is
  left out, as each device opens its own. A session in two groups is one session
  drawn by both arrangements, of which one is on show.
- Two sessions that stand for themselves are together only in a group. Whatever
  puts one beside another notes in the arrangement what came with it, and
  `app/groups/useTogether.ts` asks the host for the group; the panels stand
  meanwhile and keep their numbers, and a refusal takes out what came and leaves
  what was done since. It does the same for an arrangement from before with two
  sessions as it is shown, and uses a group its host has with the same sessions.
  Where two devices make one of the same sessions at once, both keep the first
  the host lists, and each removes only what it made. A child is a panel like
  any other and makes none.
- A session dropped on a group in the sidebar is added at the host first, and the
  window follows its list as for one another device adds; only then does it leave
  the group it came from, and a refusal of that takes it out of the new one again
  (`putIn` in `app/groups/useGroups.ts`).
- A session's own arrangement stands behind its groups. Every change of the
  window goes through `inStep` (`app/groups/together.ts`): a panel a session has
  of its own that its group does not comes into the group, minimized, and one
  closed in the group, here or on another device, is closed in the session's own.
  What was opened for a session in a group goes back as it leaves or the group is
  removed. Whose a panel is follows from who opened it (`whoseIs` in
  `core/layout/arrangement/whose.ts`).
- One rule says where a session is shown (`groupFor` and `placeOf` in
  `app/arrangements.ts`): the group on show, else the group of it used last, else
  its own arrangement.
- Whether a group has the name Floti gave it is told by comparing it with its
  sessions' names (`app/groups/naming.ts`). One whose session is called something
  else since counts as the user's own, and stays.
- Nothing in an arrangement is taken for gone before its host has told what is
  there: its sessions and terminals, and for a group its panels too. Until then
  the arrangement is neither changed by what is missing nor saved. A session in
  the restore offer keeps its place until the offer is answered, and one that
  comes back in another row stands where it stood, and the row it ended in goes
  (`wentOnAs`, by `thread`).
- What is read one after another opens in its session's one reused spot, and
  what is kept stays beside it: they are **tabs** of one panel. A session, a
  command, a terminal and a kept Files tree have a panel each, and nothing is
  opened over them. A tab is a panel's ref with its own marks, which the
  arrangement holds before or after the one in front (`Arrangement.tabs`); only
  the one in front has a place and a body that is drawn. A plugin with
  `pageStrip` has a panel for its own pages, by the mark `strip`. A web page is
  not saved, as a tab or alone. What an agent opens goes
  in that agent's session's arrangement, on show or not, and never takes the
  keyboard (`openFor`). A session already on show is focused and never drawn
  twice.
- What a panel showed before is its **trail** (`Trail`), which Back and Forward
  go along: the refs behind and ahead, 30 at most, kept by what stands in the
  place now, as its other marks are. So it goes with a panel that is moved, and
  each tab has its own. Replacing, back and forward are one function each
  (`replacePanel`, `goBack`, `goForward`). A step is a ref and nothing more: what
  leaves a panel is let go as if it were closed, and is opened again by going
  back. The trail is in `desktop.db` with the arrangement, without the web pages in
  it: those are in the window's memory alone, and Clear browsing history takes
  them out of it.
  - A web page's own history comes first (`app/panels/trails.ts`). One that was
    closed opens at its address, held to an agent's reach if it was, and main restores its
    scroll from the history entry it had (`closed` in `main/browser.ts`), unless a
    form was sent to get there.
  - Where the rest was scrolled to is in the window's memory
    (`app/panels/panelScroll.ts`) and used by Back and Forward alone. A plugin's
    or an artifact's page tells it by itself, by a script main runs in the frame
    (`main/artifacts/scroll.ts`).
- A project, settings, the artifacts, an agent, a past
  conversation and the restore offer belong to no session: each is a page over the arrangement
  (`PageKind`), and the arrangement is held under it as it was.
- Closing a panel ends nothing that runs: a session and a plain terminal keep
  their rows in the sidebar, which bring the panel back. What only the panel had
  goes once no arrangement holds it (`useClosing.ts`): an ended session's row, a
  web page no running session drives. A terminal ends by End terminal in its
  header's menu, or as its shell exits, and its panel goes with it. A session ends by End session in its header's menu, by its
  row's, or by what it runs, and the window asks first, naming its host and the
  children that end with it and any started to outlive it; the button counts
  what it ends (End 4 sessions).
- What a session started is under its terminal as capsules
  (`app/panels/SessionCapsules.tsx`), which open as panels of its arrangement. A
  child that starts opens no panel. A command that failed (it exited with a code
  other than 0 and nobody stopped it) keeps its capsule until it was looked at
  here, or the same session starts a later command (`lastFailedCommands`,
  `useFailedCommands`). A session that ended while it had no terminal in the
  window has its last lines in its panel, read once from the host
  (`session:lastLines`, protocol 4.24), which keeps the last 40 of any session in
  memory. A phone shows an ended session's when it did not follow its terminal to
  the end. A client reads them; no agent tool reads an agent session's.
- A session a person started that has exited keeps its row in the desktop's
  sidebar, on show or not, until the user closes it: the row leads to what it
  last showed and to its Resume (`inSessionTree` in `core/layout/family.ts`).
  One a person ended, from any device, and a child that has exited, a kept
  child and a command child included, have no row. One of those on show when it
  ends keeps its row until the user moves away from it, so the end is seen; its
  panel stays until it is closed. A lost session (its
  host died or restarted under it) keeps its row as the restore offer. Every
  ended session is still in History, and a stopped child is still its parent's
  to resume by name, which gives it a row again. Each device applies the rule
  to the host's rows, because what is on show is the device's own.
- Resume in an ended session's bar resumes its conversation (`history:resume`)
  into the same panel and closes the ended one (`resumeEnded.ts`). The request
  names the ended session, and the host brings it back as it was launched, from
  its row, through the same code as the restore offer (`Hosted::reopen`);
  History names only a conversation and resumes it with no profile or mode. A
  phone keeps a session that crashed (`isCrash` in `core/layout/crash.ts`) in
  its list until its conversation runs again on any device or the user dismisses
  it there. It hears of a crash by `session:exit`, and on each connection takes
  those the host lists (`session:crashed`, protocol 4.28): the newest 20 of the
  last 7 days that were not resumed. A child's crash is its parent's to see to,
  so it is neither kept nor told to a phone, unless the child was started to
  outlive that parent and had when it crashed (`records::users_crash`). It asks an older host how the sessions
  missing from its list ended (`session:endings`).
- A session is called the same everywhere a window names it - its
  panel, its capsule, its tree row, the dialog before it is ended - by `sessionLabel` in
  `core/types.ts`: the name a person gave it (`label`), else the title its
  agent gave it (`session_title`), else its `-n` name; a child keeps the `-n`
  name its parent gave it over its own title. History has
  its own rule (`historyTitle`).
- A child that has exited, by itself or stopped, kept or not, has no capsule but
  while its panel is on show, and its parent still hears how it ended. A lost
  child keeps its own. When a parent ends, a running child started to outlive it
  stays as a top-level row naming it.

## Live sessions

- Floti never renders a session's screen and adds no approval of its own: its
  hook applies the launch's rules before the agent asks, allowing, refusing or
  leaving the question to the agent's own prompt. The host reads one thing in a session's output, OSC 7501 status
  reports, kept as the program said them (a message cut to 200 characters),
  and draws no conclusion from
  screen text. It passes every byte on untouched and puts nothing between
  the user and the TUI. What a parent sends its child (`agents_send`) waits
  in the child's queue and arrives as its next turn once it can take one, and
  a person typing in that terminal comes first;
  what a parent reads of its child (`agents_read`) is the screen as text,
  interpreted by nobody. The host keeps the screen, hands a parent its
  child's screen as text, and a command child's recent output lines and its
  last 40 at exit (`session/screen.rs`).
  A conversation, live or archived, may be rendered read-only from the
  agent's own records, never from its screen.
  This holds for every agent: no RPC or JSON mode in place of its own TUI.
- A client follows a live conversation on `session:conversation`, keyed by
  session, so it can follow several at once: a snapshot of the latest blocks
  (a prompt, an answer, thinking, a tool call), then each new block and each
  tool call's result as the agent records it, and `conversation:before` for
  earlier ones. The snapshot also says what the blocks before it came to
  (`before`): the files changed, without their lines, and the to-do list. The
  host counts them as they leave its latest blocks, so a client has the whole
  conversation's changes without reading it back. What the session and every
  session below it changed is told on `session:changes` (protocol 4.43), also
  keyed by session (`server/features/changed_files.rs`): each file once, by its
  path in the project where it was changed in a worktree, with the lines added
  and removed and the child that changed it last, and no lines. It is worked out
  from the agents' records alone, so neither the file, the worktree nor a commit
  matters. One record is read at a time, off the connection, the latest child's
  first, and the list grows until it is whole. A record that cannot be read is
  counted in the list (`unread`) and tried again after 10 seconds, then twice as
  long each time up to 5 minutes; nothing waits on it. What came of a record is kept in
  `session_changes` under the record's length and time, so one that has not
  changed is not read again, after a restart either; a record that is followed
  already is counted by that reading. `session:fileEdits` answers one file's
  edits with their lines, the latest first, a page at a time, read from the
  records when asked; for a file the list has not reached, it reads on beside the
  list, and it never says a file was not changed while a record is unread. A tool call carries the files it changed as diffs
  (`agent/edits.rs`, at most 32 KB of lines a call) and the agent's whole
  to-do list after a call that writes it, where the agent records them. A phone
  is started with the last 30 blocks and asks for more until its screen is full
  (`server/phone.rs`, which also leaves a session's `argv` out). A block
  says which pictures it has (type, size, and size in pixels where the record's
  first bytes tell it), never their bytes: `conversation:picture` answers one by
  its block and place, in pieces, from the record or the file the record names
  (`conversation/picture.rs`), only a PNG, JPEG, GIF or WebP by content of at
  most 10 MB, never by a path from a client, and never from another computer. A
  backend gives the files a conversation is kept in and a
  reader of their lines (`agent/live.rs`); the host reads what is added to the
  one last written (`conversation/`), once for everything in it that wants to
  know: the clients, the background work, the files changed and the messages to
  phones share one reading (`conversation/reading.rs`). Of a record over 4 MB
  the end is read first, so its latest blocks are sent at once whatever its
  length, without `before`, and the whole is read beside that and sent as a
  reset that has it. A backend whose records are only read from their start
  (`reader_at` answers none) and a compressed one have no such first part. A
  place every 4 MB is kept (`conversation/places.rs`), from which earlier blocks
  and an edit's lines are read; before there are any they are looked for from
  the end back. A reading a client followed is kept for 10 minutes after the
  last one left, at most 8 of them and 64 MB. A
  conversation that goes back and on another way (Pi's `/tree`) is read again
  and sent as a reset. A session that moves to
  another conversation sends a reset. Nothing recorded yet, and records that
  cannot be read or that Floti has no reader for, are told apart. No agent
  tool reads any of it.
- What a session's agent runs in the background by its own means (a shell, a
  monitor, a subagent) is told on `session:tasks` (protocol 4.26), keyed by
  session: each one's name, kind and start, all of them on every change. It
  comes from the agent's record too (`RecordReader::background`), and is told
  only while a client follows it, by the conversation's one reading once the
  whole record was read (`server/features/background.rs`). A start from before the
  session's program started was left by one that is gone and is not listed, so a
  resume lists only what still runs. Claude Code records every start and end,
  and Antigravity does for its commands and its subagents. Codex does for a
  script that goes on past its first answer, until a wait for it ends; a program
  a script leaves running is recorded only once it has ended, and its subagents
  are not told. An agent with no reader for it answers null, could not tell,
  which is never told as an empty list. Nothing of it is logged.
- The same look says which idle session waits (`server/features/behind.rs`), by
  one rule for every agent: one that says it is idle while its records say
  something runs is `shell` on `session:activity` and `sessions:overview`, as
  Claude Code says itself, since its turn ended. After the last one ends it stays
  so for 3 s, as an agent may take a turn on that, and is then idle since that
  end. Everything in the host reads that state. The records are read only while
  the agent says it is idle, and not in the pass a host starts with.
- A client gives a session a turn without its terminal on `session:enqueue`:
  the text waits in the same queue as what agents send, in the order sent and
  under the same gates, but for keys typed in the terminal before it was sent,
  which do not hold it (at most 1 MB of clients' texts a session), and `session:messages` says where each stands. It is
  not a person's typing, so it holds no other message and does not move the
  terminal's size; `session:cancelQueued` takes it back while it waits.
  `session:sendNow` gives it to the agent during the turn it waits for, before
  those ahead of it, by the keys its backend declares for that
  (`AgentInput::during_turn`): under every gate but the turn's end, and entered
  once. `session:messages` says which can be, and a client shows Send now by
  that alone.
  Its pictures come before it on `session:picture`, in pieces: PNG, JPEG, GIF
  or WebP by content, at most 10 MB each and 10 a message. The host keeps them
  in the session's launch folder under names it makes
  (`server/hosted/children/pictures.rs`), so they go with the session; those of
  a message taken back go at once, and what a crashed host had not sent goes at
  the next start. A backend says how its agent is given pictures
  (`AgentInput::pictures`): each as a paste of its path alone, which Claude Code
  and Codex attach, before the text's paste; or for Antigravity, which attaches
  no pasted path, as `@<path>` lines before the text in one paste; or for Pi,
  whose `read` tool opens it, as lines of the bare paths. Pi's record keeps a
  copy of what `read` opened, which its message shows from then on, as the file
  goes with the session. Every launch's rules let its agent read the folder
  of them unasked, in every mode. One submit key follows. After the first paste the gates
  are looked at again before each: once a person types or a prompt opens,
  nothing more is typed, and the message is told as one that may not have been
  sent (`unsure`). So is one a host or the computer went down in, with pictures
  or without: its row says that its typing began, and the next host never types
  it again. `session:interrupt` stops the session's turn with the agent's own
  stop key, pressed only while the agent's signals have it in a turn with no
  prompt open. An agent whose plugin of Floti's takes orders
  (`AgentInput::takes_orders`, `agent/orders.rs`) is ordered to stop, by a file
  in the launch folder that the plugin takes by renaming it. Its stop key is
  pressed where no one takes the order. A person's stop is ordered while a
  prompt is open too, and refuses what it asks. An agent's is not.
- A client is shown the permission prompt a session waits on (`prompt` in
  `session:activity`) and answers it on `session:answerPrompt`: allow once or
  deny, with the agent's own key, or by an order for a request no key answers
  (`server/hosted/children/prompts.rs`). The
  hook keeps each request it leaves to the agent's prompt as a file in the
  launch folder. The host shows one only while it is the one request pending,
  came with this wait and nobody has typed or used the mouse in the session
  since, and once it is surely drawn, which its backend gives a time for; an
  answer checks all of it again after a fresh read, presses one key and spends
  the prompt. A backend declares its keys and the tools they hold for
  (`PromptKeys` in `agent/input.rs`). Any other tool, a subagent's request and
  one a client is not shown whole have no answers, and are answered in the
  terminal, as is every prompt in doubt. What a prompt says is never logged and
  reaches no agent tool.
- `session:commands` answers what a session takes behind a `/`, best first
  (`server/features/commands.rs`): what its user types most, by how often and
  how lately, then the agent's built-in commands, then the rest A to Z. Each
  backend declares its CLI's own commands and which open a screen in the
  terminal (`agent/<backend>/commands.rs`), taken from the CLI's reference for
  the versions Floti is tested with; its files add theirs, less a skill marked
  as not for the user. Pi lists its own instead (`AgentCommands::given`).
  A command's aliases are answered with it, and a use by
  one is its own. Uses are counted from the history index and the texts sent
  through Floti (`history/command_use.rs`), which keeps and gives out only the
  names of commands it was asked about. The counts are kept, and a request reads
  only the rows added since, on a connection of its own; they are begun again
  once a history pass has taken prompts out.
- A session has one size, which its clients share (`session/sizes.rs`): the one
  a client last asked for with `session:takeSize`, else that of the last to
  type of the clients attached, else that of the last whose terminal reported
  one. A client that only watches, such as a phone, may ask. Its ask ends with
  `session:giveSize`, with its connection, or when a person types through
  another client, and what other terminals report meanwhile is kept for when
  the session returns to them.
  A Windows pseudoconsole knows none of what scrolled off its screen and draws
  that again from the top at another size, so there the host's screen and the
  phone's begin where it does and have blank rows at the foot where it does; a
  pty's take lines back out of the history (`crates/screen-resize`). The phone
  learns which it is from `app:info`.
- A client that opens a session's or plain terminal's stream with `follow`
  (protocol 4.23; the desktop does) is told where the terminal stands, in
  order with its bytes: its size, its position in the output and whether this
  client answers the program's queries (`terminalState`). It may ask for the
  visible screen before the history, and may name the position it had: the host
  sends only what it missed when it still holds all of that, and a full redraw
  otherwise. It holds the last 256 KB of a followed terminal's output, in
  memory, and lets go of it when the size changes (`session/track.rs`); a
  position means nothing to the host's next process. The desktop's terminal has
  the size it is told and no other, taken in order with the output: what fits
  its panel is only reported (`drawnAt` in the renderer's `terminal.ts`). Another
  device's size is drawn as it is, smaller where the panel has no room and
  scrolled in the panel, from its last rows, where the smallest letters are too
  large, with
  "Fit here" to take it back (`session:takeSize`, given back when the window
  lets go of the terminal).
- One client answers a program's queries (`answerer` in `session/live.rs`), as
  a second answer would be read as keys typed: a computer attached to type,
  else a phone attached to type. Computers that do not follow the terminal each
  answer by themselves, and the host passes on only what the one typed on last
  answers. A client that watches never does, and a
  phone's answer does not take the session's size.

## Browser pane

The browser's permissions and reach rule are in
[SECURITY.md](SECURITY.md#browser-pane), and the browser tools agents drive it
with in [AGENT-TOOLS.md](AGENT-TOOLS.md#floti-browser).

- `will-navigate` and `setWindowOpenHandler` are denied on every web-contents
  in `main/index.ts`. Browser views are exempted by a `webContents.id` registry
  read inside those guards. Widen the registry, never the guard.
- Each web page has a panel of its own, in the arrangement of the session it was
  opened beside. One opened from another page stands with it, and one an agent
  opens stands beside its session without the keyboard. A page whose panel is
  closed is closed too, unless a running session drives it: then it is a capsule
  of that session (`usePagePanels.ts`).
- From a browser view, a `window.open` with features opens a real popup
  window; `_blank` and a plain `window.open` open a page in a panel
  that adopts the web contents Chromium made (`createWindow`), so both keep
  `window.opener` (OAuth needs it), and a middle-click loads its link in a new
  page beside it. Both share the partition,
  permissions, reach rule and exemption registry. A popup shows its host in
  its title bar. A page an agent opened gets a popup only while it has the
  keyboard (a person signing in on it); while the agent drives it in the
  background, its opens are more of its pages. A popup's own popups join the
  registry under the page that opened the chain, with its reach and cap. When a
  popup that has the keyboard closes, the keyboard goes back to the popup that
  opened it, or else that page's panel takes it. A
  popup closing without the keyboard (the user went elsewhere, or Floti is
  minimised or behind another app) moves nothing.
- Sign-ins survive a restart. `browserSession()` installs `keepSignIns`
  (`main/browserCookies.ts`): every cookie a page sets without an expiry is set
  again with one 30 days out. A change to the cookie cancels a rewrite still
  pending, and a rewrite that reached the store after the cookie changed is
  undone, which the order of the store's change events shows. The partition's
  user agent is Electron's without its `Electron/` token and the app's name,
  so Google's sign-in accepts it. The cookie store is written to disk after
  each page load and, awaited, in the held `before-quit` round trip, once the
  rewrites in flight have landed (`flushBrowserCookies`, bounded at 2 s).
- A view can lose its web contents (a page that called `window.close()`). Reach
  them only through `contentsOf` in `browser.ts`. `registerIpc` wraps every
  send handler, because a throw there is an uncaught main-process exception.
- A panel's own window is `about:blank`, opened by a name main gives out once
  (`main/panelWindows.ts`) and drawn by Floti's renderer with portals: it has no
  `window.desktop` and no connection to a host. What a panel shows has an element
  of its own (`app/panels/panelBody.tsx`), and that element is what moves, so a
  draft, a terminal and a web page go with it. A frame cannot: an artifact and a
  plugin's page load once more, the artifact where it was scrolled to.
  `panelWindowKeeper.ts` keeps one window for each panel that is out. Closing
  one, or Return, puts its panel back and ends nothing. Quitting closes them
  all, and the next start opens each where it was, once what it shows is known,
  or on the main screen when its own is gone.
- A page belongs to the window its panel is in: `browser:bounds` names a panel
  window, and `leaveWindow` brings its pages back to Floti's before it goes. Each
  window has a menu layer of its own, with one menu open in all of them together.
- Any number of pages can be on screen, each a `BrowserPage` with its own bar.
  `useBrowserShowing` is told which are on show: those whose panel is drawn,
  and none while a page of Floti's lies over the arrangement.
- A native view paints over all DOM, so it hides while anything is drawn over
  it and leaves a still of the page in its place (`browser:snapshot`).
  `pageCovers.ts` decides it for each page: a dialog or a menu
  (`ui/src/lib/overlay.ts`) covers the pages of the window it is in, and a panel
  being dragged those of Floti's window. The attention toasts (needs you, While you were away)
  are drawn clear of the view while the sidebar shows, and hide it as a dialog
  does while the sidebar is hidden. The view never enters the top 36px, where
  Windows draws the window controls, except in fullscreen, when the page has
  the whole window and there is no title bar.
- A page stays up while a panel divider is dragged, and is resized at each
  step. A native view takes the mouse before the window can, so while the
  divider is held (`browser:dividerHeld`) main keeps the mouse from the pages in
  Floti's window and passes it on to the window (`passToDivider` in
  `browser.ts`), until the button is let go.
- A blank page (a new one sent nowhere yet: no address, nothing pending,
  loading, refused or wrong; `browserPageBlank` in `BrowserPane.tsx`) is kept
  off the screen too. Its view is clear until its first navigation, and a
  clear view still takes clicks, so an empty state ("New page") is drawn where
  the page would be and the view comes back the moment an address is sent.
- The bar's own menus (More, Share) and the address suggestions are drawn
  over the live page instead, in the **menu layer** (`main/menuLayer.ts`):
  one transparent `WebContentsView` per window, made with the window's first
  page, loading `layer.html`, a Floti page with the window's preload and CSP.
  It is not a browser view: it is not in the exemption registry, so
  `will-navigate` and `setWindowOpenHandler` stay denied for it. It is raised
  above every page whenever one is added or raised (`onViewRaised` in
  `browser.ts`, the fullscreen raise included). A transparent part of a view
  still takes clicks, so its bounds are always the open menu's rectangle, and
  idle it is hidden. It is shown only once its page has said it is listening
  (`browser:layer-report` `ready`), so a page still loading, or loading again,
  never shows an empty view that takes clicks; a layer whose renderer died is
  replaced by a new one at the next open. The window measures the menu by drawing it hidden and
  inert with the same recipe, places it with `placePopup`
  (`ui/src/lib/popup.ts`: dropped from its control, kept 8px inside the
  window), and sends `browser:layer` with the rectangle in CSS pixels, the
  rows as data (the window keeps what each does, by id) and the window's
  look (`lookOfDocument` in `theme.ts`: every custom property, the kind and
  the data attributes on `<html>`, painted again in the layer). Main converts
  the rectangle with the window's zoom factor, keeps it inside the window and
  below the title bar, draws the layer page at the same zoom, shows it and,
  for a menu, gives it the keyboard, so `Menu`'s own keys work. A pick,
  Escape or a click anywhere else (the page or Floti's chrome, which blurs the
  layer) closes it; main hides it, gives the keyboard back to the window if
  the layer had it, and tells the window on `browser:layer-event`, and the
  window returns focus to the control that opened the menu. A turn main
  closed takes no more content: until the window hears, it can still send
  that turn again (a pick that changes its own menu, as Open console, a zoom
  step or a width does), and that send must not show the layer again. For a blur, main
  reads where the keyboard went once Chromium has placed it: Floti's own
  window by a press on its page (`window`, a `before-mouse-event` press while
  the menu was open), or anywhere else (`blur`: the browser's page, another
  program, or the window by a way that sends its page no press, such as the
  title bar). The window can hear `window` before or after the press that
  caused it (measured: within 2ms), so it takes that press when it comes, and
  a press on the opening control is left to that control's click, which
  closes the menu. An overlay opening (a dialog Floti opens on its own, drawn
  in the window under the layer) closes a layered menu or the suggestions,
  and leaves the dialog its focus. A window resize or a panel move closes it
  from the window, and the page's panel leaving the screen unmounts the menu,
  which closes it. These menus are no overlay: no still, nothing stands down.
  Dialogs and every other menu keep the still.
- The browser's keys are one table (`shared/browserKeys.ts`): main reads it in
  `before-input-event` for a key pressed in a page, the window for a key in
  Floti's chrome, and both run the window's one dispatch. A key an agent sends
  (`agentInput`) is always the page's.
- The panels' key and the keys after it are taken in main too
  (`main/panelKeys.ts`), in the `before-input-event` of the window and of every
  page, before the browser's keys and by the key's `code`, so they work in a
  terminal, a web page, a plugin's page and an artifact, and the keyboard never
  leaves what has it. Main keeps whether they are on and which key it is; the
  table is `shared/panelKeys.ts`; the window hears `panelKeys:state` and does what
  was asked (`usePanelKeys`). A key taken reaches no page, its repeats and its
  release included, and the second press of the panels' key is let through as it
  is. The window tells main what is in the way (`panelKeys:usable`): under a
  dialog or a menu the keys are the program's, and where no panel is there to
  act on, only the switcher and the keys for the next session and the one before
  do anything (`app/switcher`). Pressed in a panel's own window, those three act
  in Floti's, which comes forward. A notice is
  no dialog: it floats, and the keys go on. A key that a program passes on
  without its `code` is told from what it types. `main.log` says why each time
  the keys are given up, and never which key. A new key is waited for until one
  that can be it is pressed, or Escape; what is down meanwhile is told on
  `panelKeys:heard`. A key an agent sends is never one of them. The list of keys is drawn in the window
  and, over a web page, in the menu layer, which hands the keyboard back for it
  as it does for the suggestions. The key to talk is recorded the same way, may
  be a modifier alone, and is never one of these ("Speech dictation").
- The console is closed until it is asked for: nothing is drawn under the page,
  no row and no count. The More menu's Console item and Ctrl+Shift+J
  (Cmd+Option+J on macOS) open and close it, as the `console` command in
  `shared/browserKeys.ts`; which pages have it open is held in `App.tsx`, so
  the menu and the key are one path. The artifact viewer's console is its own
  and unchanged.
- The mouse's back and forward buttons act on the panel the pointer is over, as
  the arrows in its header do. On Windows and Linux
  the window gets an `app-command` and main sends it with where the pointer was
  (`browser:pointerCommand`); the window finds the panel the pointer
  is over, in focus or not (`usePointerTrail`). On macOS, which has no
  `app-command`, a DOM `mouseup` with button 3 or 4 does the same, and over a web
  page nothing reads the buttons. An artifact's page keeps its keys from the
  window, so main reads Alt+Left and Alt+Right there and sends them the same way. A press is handled
  by one of the two paths, never both.
- The address bar shows `pendingUrl` while a load is under way, and `url`
  otherwise. `url` is the committed address (`getURL()`), and agent tools read
  only that. `load()` in `browser.ts`, which serves the bar and an agent's open
  and navigate, sets `pendingUrl` to the address it loads: a phrase's search
  results address, and after a redirect the address redirected to. Committing,
  failing, stopping or a load ending with nothing committed (a 204) clears it.
  After a failure the bar shows the failed address, which is where Chromium
  commits its error page. A main-frame navigation that has an `initiator` (a
  link, a form, a script setting `location`), or that goes to any other
  address, clears it and never sets it, so a page cannot put an address in
  the bar before it is there. From Enter until main answers, the bar keeps
  what was typed.
- The address bar suggests from the browser's history, the `browser_history`
  table in `desktop.db`: the newest 500 pages by last visit, with title and visit
  count. Main owns it (`openBrowserHistory`, read once into memory): `remember`
  records a visit when a page the user has commits (http or https, a real
  response, or a move within the page), and `page-title-updated` keeps its
  title. A page an agent opened is never recorded. `browser:suggest` ranks in
  main (`suggestBrowserAddresses` in `@floti/core`): the address exactly as
  typed, then an address starting with the text (after the scheme and
  `www.`), then a word start in the host or title, then a substring; ties by
  visits, then recency; at most 8 rows. With nothing typed it lists the pages
  visited last. When Enter would search, a "Search <engine> for" row comes
  first, after the top page when that page completes inline. The completion
  is selected after the caret; a deletion holds it back, so Backspace removes
  it, and Enter on it opens the page as visited. In the bar the arrows move
  the highlight (the row's address shows in the bar), Enter opens it, Escape
  first restores what was typed, and Shift+Delete forgets a page
  (`browser:forget`). The More menu's Clear browsing history empties it
  (`browser:clearHistory`). `BrowserSuggestions` draws the list from props
  alone, and is drawn in the menu layer.
- The suggestions in the menu layer never hold the keyboard: the bar keeps
  it and sends each change of rows or highlight, and the layer reports the
  pointer's pick (on the press) and hover by row. A press on the list still
  gives the layer focus, as Chromium focuses the view a press lands in; main
  sees the layer's `focus` and hands the keyboard straight back to the
  window, and the press's pick follows. Measured in the dev app, the bar then
  sees no blur at all, or a blur and a focus in the same millisecond. Focus
  moving within the window closes the list in the window; the window losing
  the keyboard is reported as `blurred`, and main closes the list
  (`closed: 'blur'`) unless the keyboard is back in the window by then. A
  person's mouse press in a page closes the list too (`before-mouse-event` on
  the page, `pagePressed`), whether or not the keyboard left the bar; an
  agent's click (`agentInput`) does not. The window keeps the same list
  where it hangs from the bar, transparent and taking no pointer: the layer's
  rectangle is measured from it, and it is the listbox the bar's
  `aria-controls` and `aria-activedescendant` point into, so assistive
  technology follows the keys' highlight by the option ids it always had.
  The list moves with the bar on a resize or a panel move rather than
  closing.
- Stop (`browser:stop`, `stop` in `browser.ts`) stops the load and any quiet
  reconnect. The reload button turns into Stop while a page loads. Escape
  stops a load from the bar when nothing is typed. In a page, main takes
  Escape only while the page is loading and is not fullscreen; otherwise it
  stays the page's. The window never takes Escape as a command
  (`COMMANDS_FOR_THE_PAGE_ONLY`).
- While a page loads (`BrowserState.loading`), a 2px indeterminate line runs
  under its address bar; Electron reports no load progress. A page's
  panel and its capsule have its site's icon, else the globe.
  The icon travels on its own `browser:favicon` event (`{ id, icon }`, a
  `data:` URL or null), never in `BrowserState`, and only when it changes:
  `page-favicon-updated` names candidates, `main/favicons.ts` fetches the first
  the page's reach allows (see [SECURITY.md](SECURITY.md#browser-pane)) and
  caches it by icon address, and a navigation to another origin clears it. An
  icon fetched for a page that has since moved on is dropped. A renderer that
  reloads shows the globe until each page next reports its icon.
- Hide a view with `setVisible(false)`, which keeps the page capturable,
  scriptable and clickable.

## Overlays and templates

- The host composes overlays in each session's launch folder under its own
  data folder, never `%TEMP%`: they hold junctions into real repositories.
- Anything removing an overlay or a shim or walking a template unlinks links
  (junctions on Windows, symlinks on macOS and Linux) and never walks into
  one. `fs.rm` with `recursive: true` has been seen to go through a junction
  and empty the repository folder it points to.
- The skill Floti ships, `floti-artifacts` (`agent/shipped_skills`), is in the
  binary and written into the launch folder of each session that has the
  artifacts tools, with or without a profile, never into a project or an
  agent's config. Claude Code is given it as one more plugin folder, named
  `floti-app`, a name no composed project takes; Codex as a line of the skill
  index; Antigravity as a link in the launch folder's `.agents/skills`; Pi as
  a folder given with `--skill`. The
  launch does not list it among its overlays. Every mode may read it, by an
  allow rule that names the folder Floti wrote and, for Antigravity, the link
  Floti made. The skills of the projects composed in are read unasked the same
  way, by rules that name each folder as the agent is given it
  (`HookBinding::skill_folders`); a deny rule still wins. What
  an artifact's pages may name, `floti/page.css` and `floti/chart.js`, is in `server/features/artifacts/shipped`.
- Launch folders are swept only at host start, and only where every owning
  process is provably dead. `EPERM` counts as alive; unknown means keep.
- Templates live in `templates` in the host's config folder: for the
  installed app `~/.config/floti`; otherwise the folder holding `templatesDir` in
  `paths.ts` (`floti-data/templates` when portable). The host reads and seeds them at
  its start. The shipped README is written only when the directory is absent,
  and nothing there is ever overwritten or removed. Starter
  (`workspace/templates/workspace.rs`, id `starter`) is the one template Floti
  ships: code, not a folder, listed first and chosen in the picker, writing
  `workspace.yaml`, an empty `repos/` and an `AGENTS.md`
  (`templates/starter/AGENTS.md`) with the workspace's name filled in. A
  manifest recording `template: minimal`, the id of the scaffold before it,
  lists, opens and launches as any other, and a request for `minimal` makes
  Starter. The in-app
  Templates manager makes templates (from a folder too, `template:fromFolder`),
  renames, imports, fills (`template:substitute`) and deletes them and edits
  their label and description; it has no file editor.
- A workspace is a folder with a `workspace.yaml`, or the `harness.yaml`
  workspaces had while they were called harnesses
  (`discovery/scan.rs`, `WORKSPACE_MANIFESTS`). Discovery, launches and
  overlays read either the same way, `workspace.yaml` first when both are
  there. `workspace:create` writes `workspace.yaml` itself, refuses a folder
  that has either, and a template cannot supply either; converting a folder
  writes that manifest and nothing else. Nothing renames or
  rewrites a `harness.yaml`.

## Terminals and session state

- `renderer/src/terminal.ts` and the host's session environment
  (`crates/host/src/session/env.rs`) are tuned for TUI fidelity (SPEC 8.3);
  `ptyEnv` (`main/pty.ts`) is main's own ptys (the spike page's and the
  drivers'), kept to match. Terminal preferences are passed into
  `createTerminal`; never route a setting through `term:*`. The palette and
  contrast options are fixed. `estimateGrid` must keep measuring the way xterm
  does.
- On macOS and Linux every session and plain terminal starts from the user's
  login-shell environment, as a terminal app's window would. The host, which
  launchd or systemd may have started with a bare `PATH` and which every
  update relaunches, reads it once in the background as it starts
  (`platform/login_env`: `$SHELL -l -i -c` running `floti login-env` between
  markers, standard input from `/dev/null`, no terminal), and every launch
  carries it ahead of its backend's own variables (`login_launch_env` in
  `session/env.rs`), so a keeper that has run since before, an older
  release's included, applies it like any launch's. Floti's session
  variables apply on top, and a session's PATH with floti's folder first is
  built on the login shell's. Only a launch waits for the read, never past
  10 s; the socket and the host's start never do. A shell that fails, hangs
  or is not set leaves sessions the host's own environment, and the host log
  says why once. Windows adds nothing. A host built for tests reads nothing
  when `FLOTI_TEST_NO_LOGIN_ENV` is set, as the testkit sets it.
- Session state comes from each backend's own signals, read only: its
  records, or the record `floti hook` writes into the launch folder. Each
  adapter names one source (`AgentBackend::status_origin`), which wins; OSC
  7501 reports fill in only while it says nothing, and a session with none of
  them shows no state. For Claude Code the source is
  `~/.claude/sessions/<pid>.json`. An agent that writes OSC 7501 itself
  (`StatusOrigin::OwnReports`, Codex, Antigravity, Pi and OpenCode) is what it reports, from
  the `idle` it writes once it takes input, but that an error its hook's record
  has stands while it rests, as OpenCode reports a failed turn as a rest; the record
  names its conversation and agent pid, and says its state only until the
  agent has reported anything. Such an agent says nothing more while it rests,
  so its last report outlives the host: the host keeps it in the launch folder
  (`report.json`) when its state changes, and the keeper, which reads on while
  no host is there, tells the next host its own. An older keeper tells none, so
  a turn that began or ended while no host was there shows at the next report.
  Stale records are filtered by liveness at read time (a hook's record by the
  agent's pid it names; Claude Code's also by when the process with its pid
  started, since after a crash another program may have the pid; Linux keeps no
  start that setting the clock does not move, so there the pid alone counts), and
  anything that cannot be interpreted leaves the session without a state.
- A command child and a plain terminal show only what their program reports
  over OSC 7501. A command's report travels as any session's activity does
  (`session:activity`, with `progress` from protocol 4.25), and once it exits
  its exit code is its state. A terminal's is in `pterm:list` (`report`, 4.25).
  Its shell says nothing when the program that reported ends, so the host tells
  by the process (`Reports` in `server/features/terminals.rs`): a report is
  listed once a look at the process table has found the program that made it,
  and is let go when that program is gone. A program that started after the
  report was read never made it (`ProcessTable::started_at_ms`). Of the others
  it is the last one started since a line was entered in the terminal, else the
  one that made the reports before it. An older program that has not reported
  yet holds one only from its second after the same line, as the first may be of
  a program that came and went unseen. Where a program that ended since the last
  look may have made it, it is nobody's: no state is shown rather than a wrong
  one. So a report made by the shell itself, with nothing running in it, is not
  shown. Git Bash's own programs lose their parent on Windows and are found by
  the console they share with the shell (`ProcessTable::console`); nothing says
  which of them started which, so the last to end of those one line started
  takes the report with it. A new host lists none that an earlier one heard. A program that needs
  the user is shown and counted, and no phone is told.
- A session an agent runs in the background (Claude Code's `claude --bg`)
  has a record that says so: `"kind": "bg"`, a `jobId`, and `"unwatched":
  true` while no terminal shows it. The status reader takes those three from
  the `.json` record alone, and the overview carries them as the session's
  `background`. It is listed as Background, not as outside Floti, in the
  sidebar, its Details and `sessions_list`. A backend with background
  sessions says what shows and stops one (`AgentBackend::background`,
  `BackgroundSessions`); Codex has none. Open (`session:openBackground`)
  starts a session on the plain backend in the record's folder running the agent's own attach
  (`claude attach <job>`), and Floti draws nothing of it. Stop
  (`session:stopBackground`) runs the agent's own stop (`claude stop
  <job>`), which keeps the conversation, with no window and a bound. Both act
  only on a job a live record of that backend names.
- Every live session an agent's own records list on the machine, whoever
  started it, is a `LiveRecord` (`AgentBackend::registry`), keyed by its
  backend and a key the backend gives it: Claude Code's pid, Codex's thread
  id, Antigravity's conversation id. The overview carries the key as `LiveSession.key` (protocol 4.13), and
  the sidebar (`live:<backend>:<key>`) and the session tools
  tell sessions apart by it, never by pid alone. A hosted session's own key
  is its record's, or its terminal's pid while it has none.
- A registry built on lock files (`agent/lock_registry.rs`) asks the OS who
  holds each file without opening or locking it (`platform/file_holders`:
  the Restart Manager on Windows, `/proc/locks` on Linux; macOS is Unknown,
  so no session of such a backend is listed there), one question over the
  folder first and file by file only when one is held, and is read on a
  cadence of its own (every 3 s, on a thread of its own), off the 750 ms
  activity pass, which reads its last answer.
- Antigravity's registry (`agent/antigravity/registry.rs`) is its presence
  locks: `presence/<conversation id>.lock` in agy's state root, which agy
  makes as its TUI opens, before any prompt, and holds with a byte-range lock
  until it exits, leaving the file behind. A held one is a live agy keyed by
  its conversation id, with or without a turn yet; its pid is agy's own, so a
  hosted agy session claims its own record by its terminal's pid, then its
  pin or its conversation, and is listed once. An agy reports its own status,
  so its record says only that it is live: a hosted one reads as its reports
  and hook say, and an outside one has no activity. Its folder is the one its
  conversation started in, the first of its `WorkspaceURIs` in
  `cache/conversation_metadata.json`, read by History's reader
  (`agent/antigravity/history.rs`, `folders`) only while a lock is held; agy
  writes the entry as it creates the conversation, and until then the
  folder is unknown. Nothing else in the state root is opened: no
  conversation database, transcript or credential. A record carries no
  start time: a resume reopens the same presence file,
  so its age is the conversation's, and a held lock is never a crashed
  run's leftover.
- Codex's registry (`agent/codex/registry.rs`) is the threads its server
  holds: `thread-writer-locks/<thread id>.lock` under `CODEX_HOME`, live
  while a process holds it. Who holds it is asked of the OS without opening
  or locking it (`platform/file_holders`: the Restart Manager on Windows,
  `/proc/locks` on Linux; macOS is Unknown, so no Codex session is listed
  there). A `codex` TUI is a client of a shared app-server daemon, which
  holds every thread, so a record's pid is that server's
  (`LiveSession.sharedProcess`): it is joined to no hosted session for its
  status or pid and has no tree of its own; a hosted Codex session claims the
  thread its hook names, so it is listed once. Codex lets a thread go about a
  minute after the last TUI showing it ends, so an outside Codex session
  stays listed that long. The activity pass remembers the conversations
  hosted sessions were in, so a hosted session's thread is never listed as
  started elsewhere after it is closed; it is forgotten once Codex lets it
  go. Asking the OS costs a Restart Manager session on Windows, so the
  registry is read on a cadence of its own (every 3 s, on a thread of its
  own), one question over all the lock files first and file by file only
  when one is held; the pass reads its last answer. Its folder comes from its
  row in `state_<n>.sqlite` (`threads.cwd`), which Codex writes from the
  first message on; until then the record says so
  (`LiveSession.detailsPending`). The database is in WAL mode, and a reader
  that opens it while Codex does not would leave `-wal` and `-shm` files in
  Codex's folder, so it is opened only while a thread is held and both files
  are there; otherwise the folder is unknown. The row's `name`, title, preview and first
  message are never read: Codex fills `name` with a summary of the
  conversation itself. A sub-agent's or reviewer's thread (a JSON `source`)
  is part of another session and is not listed.
- `floti hook <format>` is the one program that applies a launch's rules
  inside an agent (`crates/host/src/agent/hook`). The agent runs it at a
  session's start, before each tool, when it is blocked and when a turn ends,
  with the event in its own format on standard input. For a backend with a
  hook binding (`AgentBackend::hook`), the host writes `rules.json` (the
  rules in Floti's grammar, the mode and the session's folders) into the
  launch folder before the agent starts, names the folder in
  `FLOTI_LAUNCH_DIR`, and gives the agent the hook command; none of the rules
  is on a command line. The rules end with a deny of every write into the
  launch folder, which no other rule or mode overrides, so the agent cannot
  rewrite its rules or its status. Before a tool the hook answers allow,
  ask or deny in the agent's format, or nothing for Defer (Auto, no rule named) and for the
  agent's own bookkeeping tools, which never reach the matcher. A deny says
  why in one sentence, in the reason field each format has (Claude Code's
  and Codex's `permissionDecisionReason`, Codex's permission-request
  `message`, Antigravity's and Pi's `reason`, the `floti` format's `reason`):
  "Floti refused it: <action> <cause>." The matcher (`rules::judge`) gives
  the first refused part of the action (one command of a line as written,
  the path read or written, the tool, the web action) and what refused it:
  a deny rule as the launch spells it, a path Floti cannot place (a
  variable, a glob, a relative path after a `cd`) under a deny rule that
  might cover it, with "Write to a literal path instead.", a line it cannot
  read with the splitter's reason, or the mode by its UI name (Plan refuses
  writes and commands no rule allows; Don't ask refuses what no rule
  allows, an ask rule's actions included, but for a read in the session's own
  folders, which no mode asks about). A quoted action is cut to 160
  characters. The hook's own refusals (an event or rules it cannot read, a
  fault) say so instead. An answer it cannot write whole, an allow too, ends
  it with the exit code the agent takes as a refusal
  (`EventFormat::refusal_code`: 2, and none for Antigravity) and a line on
  standard error. The reason goes only to the agent that tried the
  action and is never logged. The hook
  reads its event to the end of its input, and gives up once the agent its
  environment names (`CLAUDE_PID`) has ended, or, where none is named and
  running as the hook starts, the process that started it
  (`platform/starter`), or after 10 minutes; an input given up on is an event
  it cannot read. An agent
  whose own modes stand for Floti's (`EventFormat::modes_are_its_own`, Claude
  Code's) runs in the same mode of its own, so for it the hook answers only
  the rules, the launch folder's deny included, and gives no answer to what
  they do not name, in every mode as in Auto; the mode table decides the
  rest only for an agent with no modes of its own. It writes
  `status.json` (state, blocked kind, conversation id and file, agent pid, the mode
  the agent says it runs in, time) through a temporary file and a rename, and
  for Claude Code `context.json`: the model's window and the variables that set
  the size it compacts at (`agent/claude_code/window.rs`). Rules it cannot read, events it
  does not understand and a panic of its own are answered ask, or deny in
  Don't ask (the rules' mode, or the mode the agent's event names when the
  rules cannot be read), never allow.
  It starts no process, opens no socket and reads nothing beyond the launch
  folder, since it runs once per tool call.
- Pi has no hooks file, so the hook is run by an extension of Floti's own
  (`agent/pi/extension/floti.ts`, given with `-e`), as `floti hook pi`: before
  every tool call, and as a session starts, works, waits at a dialog, settles
  and ends. A refusal stops the call with its reason, and an ask is Pi's own
  `confirm`, refused where Pi has no dialog. The hook is told as that dialog
  opens and closes, so a client is shown it and can answer it; another
  extension's is answered in the terminal. A hook that is missing, fails,
  prints nothing it knows or takes 30 s is an ask, or a refusal in Don't ask.
  The record it leaves also names the session's file. The extension registers
  Floti's tool families with `pi.registerMcpServer`, for Pi's own search to find
  ([AGENT-TOOLS.md](AGENT-TOOLS.md#how-the-tools-and-their-texts-reach-each-agent)),
  and answers Pi's question about trusting a project for this session only: yes where nobody is at the
  terminal or nothing in `.pi` starts a program, else it is Pi's to ask. What
  only an extension can learn, the context's tokens and window and Pi's
  commands, it keeps in the launch folder's `pi.json`.
- OpenCode has no hooks file either, and Floti's plugin runs `floti hook
  opencode` (`agent/opencode/plugin/index.ts`) for each action OpenCode would
  ask its permissions for, in the session and its subagents alike. It answers
  after the user's own plugins, so Floti's word is the last but for a refusal
  of OpenCode's own rules, which stands. A command is decided once, by its whole
  line. The plugin asks before they run for what OpenCode would not ask for, or
  not for all of it: a command line that is more than plain commands one after
  another (a quote, a redirect or a variable is enough), whole, and a tool of
  another plugin. A person's yes there answers OpenCode's own question for the
  same call and the same thing, once. What the user saved with "Always allow" in
  OpenCode's dialog holds where nothing but the mode asks, for a
  line of plain commands or another action. A rule of Floti's that asks or
  refuses stands over it,
  and an allow in an agent's own definition does not count. A hook that is missing, fails, answers
  nothing it knows or takes 30 s is a refusal, and so is one that cannot read
  the rules or the event, in every mode. The plugin's other part
  (`plugin/tui.ts`) runs in OpenCode's screen and says which session is on it,
  whose state and conversation are the session's. What OpenCode's dialog asks a
  person the plugin tells the hook too, which keeps it for clients. The context's tokens and
  window and OpenCode's commands are in the launch folder's `opencode.json`.
- How Pi binds to the rest of the contract (`agent/pi`):
  - A launch is `pi --session-id <id> -e <launch>/floti.ts`, with the id
    Floti picked, then `--append-system-prompt`, `--skill`, `--model
    <provider>/<model>` and `--thinking <level>` where there is something to
    give, and the prompt behind `--`. A profile's and a role's extensions are
    an `-e` each, less those of a package Pi has installed (`packages.rs`):
    it loads that itself, and does not start with a tool registered twice.
    A launch writes nothing in its folder, `~/.pi/agent`.
  - Modes: Floti's table through the hook. Pi has nothing that judges a call
    for Auto, so Auto is not offered, and a child nobody attends runs in
    Don't ask.
  - Instructions: Pi reads one file of each folder from the top of the drive
    down to its working folder, `AGENTS.md` before `CLAUDE.md`. The rest is
    composed into a file of the launch folder. Given an addition, Pi no longer
    looks for an `APPEND_SYSTEM.md`, so the launch names the one it would have
    read first. Skills it does not find itself are folders given with
    `--skill`.
  - Models: `pi --offline --list-models` (`models.rs`), kept as Codex's
    catalog is and read again when `models.json`, `models-store.json`,
    `auth.json` (its time alone) or `settings.json` in its folder changes. The
    levels of a model come from the first two; `enabledModels` in its settings
    are the user's favorites. A list with a model in it is Pi signed in; with
    none, a provider `pi auth check` says is ready is, and otherwise it is
    Unknown.
  - Local models: Floti's extension registers them as a provider of that launch,
    with the address and the key from its environment. A model among them is
    given its tools from the start or through `codemode`, never through
    `tool_search`.
  - Version: `pi --version` against `TESTED_VERSIONS` (1.11.0 up to 1.13.0).
  - Status is its own OSC 7501 reports, which it writes because the launch
    sets `PI_PROGRAM_STATUS=1`. A `/compact` that Pi refuses or that fails
    reads as idle.
  - Setup (`agent/pi/setup`, `piSetup:*`): the servers in `models.json`, the
    choices in `settings.json` and Pi's packages, changed only when the user
    or an agent of theirs asks. A change reads the file afresh, edits only the
    bytes of what it changes, is checked whole by Pi's own rules and replaces
    the file in one step, `settings.json` under the lock Pi takes for it. A
    file Pi would ignore is told by its line and never written. A server is
    asked for its models from the host. A command a person has to watch or
    answer (`auth login`, `install`, `update --extensions`) runs in a plain
    terminal through `floti shown-command`, which keeps one that failed open;
    the rest run windowless. llama.cpp is a provider of an extension Pi has
    built in, which `pi auth` does not know: Pi itself is opened at its
    `/login llama.cpp`, and asked whether it is set up, with an extension of
    Floti's (`extension/llama.ts`, written to the data folder). Each change is
    answered with a number that undoes it while the host runs and the file has
    not changed since.
  - Turns: a bracketed paste, a 250 ms pause and Enter; one Escape stops.
    Ctrl+C is never sent.
  - Conversations are its session files, `<time>_<id>.jsonl`, which are there
    from the first message on. They are looked for in `sessions` in its folder
    and wherever `PI_CODING_AGENT_SESSION_DIR` or `sessionDir` in the user's
    settings, or those of a project Floti knows, says, and where they were
    last found (`history.rs`). The projects are read from the host's rows at
    each look, so a host that has just started finds them too. A file
    is a tree of entries, and the conversation the way to the last one
    (`entries.rs`), which History, the archive and the chat (`live.rs`) read
    alike.
  - A resume finds the file first, as Pi begins a new conversation without a
    word where it is not there. With none, as for a session nothing was said
    in, it is `--session-id <id>` again and the launch says that it starts
    empty.
  - The context's tokens and window come from `pi.json` while the session
    runs, and the tokens from its last answer after. Its commands are those in
    `pi.json`, or for an ended session the templates and skills on disk.
  - No session inherits what Pi sets for the programs it runs
    (`PI_SESSION_ID` and the others in `STRIPPED_ENV`), so one started from
    inside Pi is not taken for part of it. The user's own `PI_*` settings
    reach every session. Tests move its folder with `FLOTI_PI_AGENT_DIR`,
    without which the fake refuses to start.
  - On Windows the `pi.cmd` of npm and that of the pi.dev installer
    (`managed.rs`) are run as Node on their script. With any other, an opening
    prompt that `cmd.exe` would cut or change is refused.
- How OpenCode binds to the contract (`agent/opencode`), version 2 only.
  Version 1 has the same command and is refused with how to upgrade; Floti asks
  a program its version and nothing else until a person starts a session on it,
  as the first start of version 2 converts version 1's conversations.
  - A launch is `opencode --standalone --session <id>`, with the id Floti
    picked and everything else but the local models in `OPENCODE_CONFIG_CONTENT` and
    `OPENCODE_CLI_CONFIG_CONTENT`, laid over the user's own config. No file of
    the user's or the repository's is written.
  - That config names Floti's plugin (`plugin/index.ts`, written into the launch
    folder) and asks before every action, which holds should the plugin not
    load. It runs none of the user's automations.
  - The plugin makes the session and marks it, so that OpenCode's background
    service takes up no turn of it, which it would without Floti's rules. The
    service closes a marked session whose turn it finds; the plugin opens it
    again at each launch and once a second. A session to reopen is never made:
    one that is not there is a problem.
  - No message goes out before the plugin has said that the session is ready
    (`AgentBackend::readiness`): `opencode.json` in the launch folder names no
    problem, and `screen.json` says the screen is up. The first message is
    therefore none of the command line's. It is the first in the session's
    queue (`Launch::first_message`), and typed as any other. A session with a
    problem, or that is not ready within 30 s, is ended
    (`hosted/children/ready.rs`): its terminal ends on the reason, and a child's
    parent hears it as a launch that failed.
    - Local models: every launch has them as the provider `floti-local`
      (`agent/opencode/local.rs`), its key named by its variable. They are in
      `local-models.json` of the launch folder, which `OPENCODE_CONFIG` names, as
      a variable holds no more than 32,767 letters on Windows. OpenCode reads
      that file beside the user's configs. Where the user has set the variable
      it stays theirs, and the inline config has as many models as fit, the
      launch's own always.
      A config of the user's or a project's with a provider of that name is left
      alone: Floti gives none beside it and refuses a launch on a local model.
      A model whose template turns thinking off has the efforts `none` and
      `medium`, any other that reads levels has those.
  - OpenCode's screen picks a model for each message, so the plugin sets the
    model and effort as the launch's first message comes in: Floti's choice, or
    in a reopened session the one it had. What the user picks after that
    stands. A subagent works on the model of the session it works for, unless
    its definition names one, whatever its call asks for, and a title or a
    summary is made by the session's own model, so nothing goes to a model
    nobody chose. Where the user's config names another provider's for one,
    the plugin's answer is refused: for a summary OpenCode then takes the
    session's model, so the launch's config names none, and `/compact` works
    after a move to another provider. For a title it names the launch's, which
    the plugin replaces with the session's own where it can.
    An effort the model does not have leaves it its own. That, and tools of
    Floti's that did not start in time, the session is told in one line once it
    rests, as the model answers what it is told during a turn. While
    the session is not made, marked and on its model, the plugin refuses
    messages and tools, and gives each request a model there is none of, which
    ends it unsent.
  - Its models are `opencode models`, read once a client looks and not as the
    host starts, and its sign-ins `opencode auth list` (`models.rs`). Both runs
    are given a config that starts none of the user's plugins, tool servers or
    automations, though OpenCode may ask a provider the user is signed in to
    for its models. Whatever Floti runs of OpenCode but `--version` has
    `--standalone` or `--stdio`: without one, OpenCode's shared service stays behind with
    Floti's config, and the user's own OpenCode works in it. Any run of version 2 but `--version`
    converts version 1's conversations, so where there is a database neither
    is run before version 2 has: a session of Floti's, its service's file, the
    `latest` folder its screen keeps in its state folder, or the sign-in opened
    from Floti. The one list with each model's efforts carries the user's keys,
    so Floti offers the usual ones, and the plugin leaves a model its own.
  - Nothing tells of a provider connected or removed, so a look at the models
    (`agents:list`, which a client also sends as a model picker opens) compares
    the times and sizes of the database and its `-wal`, and the times of its
    config files, with those there once the last read had ended, as the run
    itself writes there. Where they differ, or the last read failed, the list is
    read again, one read at a time, the old one given meanwhile. The database is
    never opened.
  - `agents:connectProvider` runs `opencode auth login` as the user's own, in a
    plain terminal of the host (`ProviderSignIn`), and reads the models again
    once it ends. A backend that has one says `connectsProviders`, and the
    desktop's model picker then ends with **Connect a provider**.
  - A turn is typed as a bracketed paste, a 250 ms pause and Enter, during a
    turn too, which takes it in at its next step. The path of a picture, pasted
    by itself, attaches it. Enter allows what its dialog asks, once, and
    Escape rejects it.
  - OpenCode's stop keys stop the session on screen alone. Its subagents work
    on, and the report of each begins a turn of the session. So a Stop is an
    order: the plugin interrupts every session of the process that has a turn,
    and for a second what the reports begin, until the user sends something.
    The keys are the fallback. A subagent's request is answered by an order too,
    as Escape there asks for a reason, and stays open for a client until the
    plugin says it is answered, whatever is typed.
  - OpenCode takes up a turn that was cut off, so before the host ends a session
    in a turn, because a person or a parent stopped it or its parent ended, it
    orders the stop and waits for it, 4.5 s at most. The mark covers the ends
    that leave no time for it: a crash, and the host's own stop.
  - Its conversations are in its database, which Floti never opens. A running
    session's chat is written by the plugin as it happens, a line for each
    thing, under the launch folder's `conversations` (`record.rs` says the
    shape). OpenCode's reports and its events come apart, so a turn can read as
    over before its events are written. What a call leaves running in the
    background is therefore written as the call ends (`execute.after`), which
    the turn waits for: a session is never idle with a command the host does not
    know of. The chat begins with what was there before, what is undone among it marked
    as such, holds no picture and no text over 1 MB, and is replaced by its later
    half at 32 MB. As the launch folder is removed, the file of the conversation
    the session was in is read as a plain file, through no link, and becomes the
    copy if it is the whole conversation and goes on past the copy there is. A
    conversation Floti did not start is marked as its first message goes in.
  - Past ones are asked of its own server (`server.rs`), `opencode serve
    --stdio` on loopback in two empty folders, with a password in its
    environment alone, nothing of the user's loaded and no automation run. It
    is asked for sessions and their messages and nothing else, as it would
    answer with the user's keys too. `history.rs` keeps a copy of each in the
    same shape. The server is started when History is looked at or a session
    ended, and the database's size or time changed, and ends with the look, in
    10 s at most, or with the host. A look that fails is an error, never an empty
    history, and a copy goes only by a list read to its end. Before a resume it
    is asked for that conversation, whatever the copies say; where it cannot be
    asked the launch finds out.
  - It reads `AGENTS.md`, or `CLAUDE.md` where a folder has none, from its
    folder up to the user's own, and the skills it finds there, which are not
    named again. What it does
    not reach is composed into the launch folder's `instructions.md`, with the
    agent's body and Floti's guide, and named in the config beside the folders
    of skills.
  - Tests move all its folders with `FLOTI_OPENCODE_DIR`, without which the
    fake refuses to start.
- Claude Code is hook-bound (`agent/claude_code`). Its binding writes the
  launch's `--settings` file, `settings.json` in the launch folder, with
  `floti hook claude-code` on SessionStart, UserPromptSubmit, PreToolUse,
  PostToolUse, PostToolUseFailure, PermissionRequest, Notification, Stop and
  StopFailure, as one bash-safe command line (Claude Code runs hooks through
  Git Bash on Windows); nothing is written under `~/.claude`. Its modes are
  Claude Code's own (manual is `default`), and it is launched in the one
  Floti names, so its own mode, its user's own rules and its read-only
  command allowance decide what Floti's rules leave unnamed, as before the
  hook. A launch that names no mode passes no `--permission-mode` and its
  rules say Auto. No allow rule is on the command line. Each deny rule, and
  the launch folder's own, is also passed in `--disallowedTools` in Claude
  Code's spelling (`deny_backstop`: a write on a path as `Edit` alone, which
  Claude Code applies to every tool that edits a file, and on every path as
  `Edit`, `Write` and `NotebookEdit` each; a path in Claude Code's form, `//`
  for an absolute one), so a hook that cannot run (Claude Code takes a hook that fails to
  start as a non-blocking error) still leaves the deny rules held. A deny rule in the
  user's own Claude Code settings beats a hook allow, and Plan refuses
  writes whatever the hook says. Status still comes from Claude Code's
  session records.
- Codex is hook-bound too (`agent/codex`), and everything it is given is
  given for the one launch, as `-c key=value` overrides written by a TOML
  serializer and variables in its environment; nothing is written under
  `$CODEX_HOME` (`~/.codex`) or into the repository. `floti hook codex` runs
  at SessionStart, PreToolUse and PermissionRequest (`-c hooks.<Event>`, with
  `--dangerously-bypass-hook-trust`), spelled as one line for the shell Codex
  runs hooks in (Windows PowerShell on Windows, `sh` elsewhere). Codex takes
  only a deny before a tool and an allow or deny at a permission request
  (`Point::PermissionRequest`), so the hook refuses at PreToolUse, lets
  through at PermissionRequest, and otherwise prints nothing. What it cannot
  decide it refuses, since Codex goes ahead on anything else: an event it
  cannot read, or a fault of its own, with exit 2, and a tool call whose
  rules it cannot read with a deny. A hook that times out (30 s) or crashes
  lets the call go ahead, so the launch's own mode is the bound. Its modes are
  its own: each of Floti's maps to its approval policy and sandbox (Plan
  `-s read-only -a never`, Ask and Accept edits `-s workspace-write -a
  on-request`, Don't ask `-s workspace-write -a never`, Bypass
  `--dangerously-bypass-approvals-and-sandbox`, Auto `--approve-for-me`
  alone, which implies the workspace-write sandbox; Codex refuses `-a` or
  `-s` beside it). Its sandbox runs whatever stays inside the workspace
  without asking, so in Ask and Accept edits it asks only before leaving it,
  and in Don't ask refuses only what leaves it; its descriptor says so
  (`sandbox_runs_workspace_actions`) and the launchers say it under the
  pickers. On a local model it runs with the provider `floti_local` and the
  profile `floti-local`, whose file beside the user's `config.toml` is where
  Codex keeps what they pick in such a session, and with a catalog of the local
  models in the launch folder (`codex/local.rs`). Every field of the provider
  that `-c` can set is Floti's; where the user's config gives that name a field
  it cannot, such as headers, the launch is refused. It needs nobody signed in.
  The tool families are `mcp_servers.floti_<family>`
  with the session's token in `FLOTI_AGENT_TOKEN` (`bearer_token_env_var`).
  It reads `AGENTS.md` and `.agents/skills` itself from its project root down
  to its folder; inside a workspace the root is the workspace
  (`project_root_markers` names its manifest), elsewhere the repository
  (`.git`), else the folder alone. The rest of the composed instructions, and
  the index of the skills its walk does not reach (`Delivery::Walked`), go as
  `developer_instructions`. Codex reads those from no file Floti could give
  it (`model_instructions_file` replaces its own base instructions;
  `--profile` reads only its config folder). Every launch, of any backend,
  is measured as it will start, the hook's arguments on it, against the
  OS's rules (`platform/launcher/command_line.rs`: Windows' 32,767-unit
  command line less room for a launcher script's own start, `cmd.exe`'s
  8,191 for a batch file, `sysconf(_SC_ARG_MAX)` and Linux's per-string
  limit elsewhere), and one past them is refused with the backend's
  sentence (`command_line_too_long`; Codex's names the instructions' length
  and the overlays they came from). Nothing is dropped to fit. On Windows the npm shim
  `codex.cmd` runs as Node on its script (`platform/launcher/npm_shim.rs`),
  so no argument passes through `cmd.exe`. Codex is found in the user's
  program folders, then on the `PATH` of the environment the host was given
  (a test's names none, so no test finds a real one).
- How Codex binds to the rest of the contract (`agent/codex`):
  - Asking Codex: every question put to it (`--version`, `debug models`,
    `login status`) runs as the root of a process tree of its own and is
    bounded (`ask.rs`, ten seconds); past the bound the whole tree is ended,
    a process Codex started that still holds its output included, and the
    question has no answer. Nothing that went unanswered is kept.
  - Models and effort: its own catalog, `codex debug models` (`models.rs`),
    read for each executable it runs on a thread of its own, started as the
    host starts (`catalogs.rs`); nothing the host serves waits for it. Each
    client's welcome is made as it connects, waiting up to three seconds for
    a read still in flight, so a client that connects later is offered a
    catalog read since. A read that went unanswered is asked again a minute
    later; one Codex answered is kept for the version `codex --version`
    reported when it was read and for the identity of the file the
    executable runs (`FileIdentity` in `platform/launcher`: an npm shim's
    script, else the program, by size and modified and created time and,
    for a package's script, the version its `package.json` names, since npm
    writes a fixed modified time and often the same script; read without
    running anything). The version is kept the way every backend keeps its
    own (`agent/kept_version.rs`, Claude Code's too): for the executable and
    that identity, kept by whatever asked first, a launch, setup or doctor,
    and asked again by the first of them to see the file changed, so all
    three follow an update together. While that file is unchanged nothing is run,
    so opening a launcher (`agents:list`) starts no process. Once it changes
    the version is asked again before the catalog is used: the same version
    keeps it, any other reads the catalog afresh, and a new version setup or
    the status checks see drops a catalog kept for another, so an update in place
    (`npm i -g @openai/codex`) shows its models without a host restart and
    an older version's catalog is never served for a newer one. A launch,
    and a start judging an agent's effort with no model
    (`AgentBackend::efforts_for_start`), waits for the read within its
    bound. The launchers offer the models Codex's picker lists
    (`visibility: list`), in its order, and each model's own levels, Codex's
    words as its catalog prints them (`ultra`, `persistent` and any other);
    with no catalog to read they offer no model and the five levels every
    client knows, and Codex decides. A launch passes `-m <slug>` and
    `-c model_reasoning_effort="<level>"`, from the launcher, a profile or a
    Floti agent alike, and an effort the named model lacks
    (`AgentBackend::efforts_of`, hidden models included) is refused before
    anything starts, in a sentence naming the model, the level and what the
    model takes.
  - Version: `codex --version` against `TESTED_VERSIONS` (0.174.0 through
    0.180), kept for the executable and the file it runs
    (`agent/kept_version.rs`), asked again once that file changes;
    outside it the launch goes ahead with no warning, and Settings, setup and
    doctor say so. Every launch, a resume included, passes `-c check_for_update_on_startup=false`: the menu Codex
    otherwise opens on when there is a newer one installs it and ends the
    session at the first Enter.
  - Sign-in: what `codex login status` says ("Logged in using …" is signed
    in, "Not logged in" is not, anything else Unknown). It names the way it
    signed in only for a way Floti knows (ChatGPT, an API key), and says just
    "signed in" for any other, keeping nothing else Codex printed;
    `auth.json`, `.sandbox-secrets` and a sign-in in the OS keyring are never
    opened.
  - Children and turns: as every backend's ([AGENT-TOOLS.md](AGENT-TOOLS.md),
    floti-agents). A child runs unattended in Auto, Codex's own reviewer
    (`--approve-for-me`), which like `-a` and `-s` keeps Codex from showing
    a folder-trust prompt, and `--dangerously-bypass-hook-trust` skips the
    hook review, so nothing asks before its first turn. A turn is a bracketed
    paste, a 250 ms pause and Enter (CR); Escape interrupts a turn (Codex
    runs no Stop hook then and reports idle). The host confirms a typed turn
    from Codex's own reports.
  - Setup and `floti doctor` list it with its version and sign-in
    (`this_computer.rs`), and the desktop's setup view shows the same
    (`workspace/setup.rs`). Codex is an agent the user may add: where it is
    not installed they say so in a line that fails nothing. Only Claude
    Code, the default, missing is a problem.
- Antigravity (`agy`) is hook-bound too (`agent/antigravity`), and
  everything it is given is in the launch folder, which it is pointed at
  with `--add-dir`, and one `--settings` file there for this session only;
  nothing is written under `~/.gemini` or into the repository. A launch is
  `agy --no-server --add-dir <launch> --settings <launch>/settings.json
  [--mode plan|accept-edits|auto] [--model <model>] [--effort <level>]
  [-i <prompt>]`; `--no-server` keeps a
  Shared Server from starting and outliving the session. `floti hook
  antigravity` runs from `.agents/hooks.json` at SessionStart (agy's first
  prompt, never its start), PreInvocation (a turn), PreToolUse (every tool)
  and Stop, through the system's command processor, so its line is spelled
  for `cmd.exe /s /c` on Windows (`CommandShell::system_line`: the
  program quoted with `%` and `!` outside the quotes, every argument's
  special characters caret-escaped) and `sh -c` elsewhere. Every answer
  before a tool is printed in agy's words, `auto_approve`, `force_ask` or
  `deny`, with exit 0, since agy reads no other; what the hook cannot decide
  it asks about, never allows. So an answer it cannot write is no answer to
  agy, whose settings' denies and own mode then decide. agy's modes are not Floti's: Plan, Accept
  edits and Auto pass as `--mode`, Ask, Don't ask and Bypass run in agy's
  Default (`agentMode: ""`), and the hook answers every action by Floti's
  mode table but in Auto, where agy's own judge decides what no rule names.
  A rule agy was measured to hold in a settings file is also written there
  in its spelling (`launch::agy_rule`, the one place that grammar lives),
  and agy holds it ahead of any hook answer, even when the hook fails or
  times out (30 s). Denies: one whole command line, `command(<line>)`; an
  absolute file or folder, `read_file(<path>)` and `write_file(<path>)`,
  which agy compares without case or slash direction, a folder covering
  everything under it (a Floti `<folder>/**` is written as the folder, so
  the launch folder's own deny is `write_file(<launch folder>)`); and one
  tool, `mcp(<family>/<tool>)`. An allow: one tool, `mcp(<family>/<tool>)`.
  agy accepts a `*`, `**` or a command meant as a prefix and matches
  nothing with it, and ignores a kind it does not know, so none of those is
  written: such a rule, a site, a search and one of agy's own tools are the
  hook's alone. A list under `permissions` in a `--settings` file replaces
  the user's list of the same name, so the launch's `allow` and `deny` each
  start with the entries saved in the user's own `settings.json`, as agy
  spelled them (`config::saved_permissions`), and a list Floti does not write
  stays the user's. A file that is there and does not read is a launch
  warning, as the user's deny rules are then not in force. The settings also
  trust the session's start folder exactly (agy's trust is for that folder
  only, not inherited from a parent), as given and, where it differs, as it resolves (links followed, without
  Windows' `\\?\` prefix), so agy shows no trust prompt for a project
  reached through a link (`trusted_folders`). agy
  reads `AGENTS.md`, `GEMINI.md` and `.agents/` itself from its folder up to
  the repository's root (`.git`), else the folder alone, and puts them and
  the launch folder's in an order of its own; the rest of the
  composed instructions go as always-on rules in `.agents/rules/` in the
  launch folder (cut under agy's 23,000-character cap per file), and the
  skills of projects its walk does not reach are linked into
  `.agents/skills/` there. Status is agy's own OSC 7501 reports, which it
  writes only once `AGY_CLI_OSC7501=on` says the terminal takes them, with
  `AGY_CLI_OSC7501_MESSAGES=brief` so no conversation text rides in one
  (its `blocked` report `Approve plan` with no turn going is a turn that ended
  with a plan to review, at an open composer, and reads as `done`:
  `AgentBackend::read_status_report`);
  the hook's record names the conversation (the root one) and agy's process
  (the hook's parent, or its parent's parent past `cmd.exe` or `sh`). Its
  state root, `~/.gemini/antigravity-cli`, is read-only to Floti, and its
  token file there is a credential path nothing opens. A turn is a
  bracketed paste, a 250 ms pause and Enter; Escape interrupts it. agy is
  found on `PATH`, then where its installer puts it
  (`%LOCALAPPDATA%\agy\bin`) and the user's program folders. Tests run the
  fake agy with its state root moved by `FLOTI_ANTIGRAVITY_STATE_DIR`, which
  the real agy never reads, and no launch ever sets `USERPROFILE`.
- How Antigravity binds to the rest of the contract (`agent/antigravity`):
  - Asking agy: `--version`, `models` and `login --status` each run bounded
    as the root of a process tree of their own (`ask.rs`), as Codex's
    questions do.
  - Models and effort: its own catalog, `agy models` (`models.rs`), which
    lists one `<model>-<effort>` id a line (`gemini-4-neon-low`), or a bare
    model that takes no effort. The launchers offer each base model, in
    agy's order, with the levels its ids name. The catalog is read and kept
    the way Codex's is, by the same reader (`agent/catalogs.rs`): off the
    host's start, per executable and the version it reports, and read again
    once the file it runs changes and reports another version, so an
    `agy update` shows its models without a host restart. agy fails
    `models` after about ten seconds offline; with no catalog the launchers
    offer no model and the five levels every client knows, and agy decides.
    A launch passes `--model <base>` and `--effort <level>`, from the
    launcher, a profile or a Floti agent alike, and an effort the model
    lacks is refused before anything starts, naming both.
  - Version: `agy --version` against `TESTED_VERSIONS` (1.6.0 up to 1.7.0),
    kept with the catalog for the file it runs and asked again once that
    changes, since `agy update` replaces it in place; outside the range the
    launch goes ahead with no warning, and Settings, setup and doctor say so.
  - Sign-in: what `agy login --status` says (`sign_in.rs`): exit 0 is signed
    in, exit 1 saying it could not verify its saved credentials (offline) is
    Unknown, exit 1 saying it is not signed in is signed out, and anything
    else, or no answer within the bound, is Unknown. The account it names
    is never kept.
  - Its own setup: until agy has been run once, its onboarding record
    (`cache/onboarding.json` in its state root) is missing and its TUI
    waits on a colour-scheme screen and sends no report. Floti reads only
    that the record is there and finished (`AgentBackend::unfinished_setup`);
    without it agy is not ready (`Availability::NotSetUp`, "run agy once
    to finish its setup") and its sign-in is not asked.
  - Children and turns: as every backend's ([AGENT-TOOLS.md](AGENT-TOOLS.md),
    floti-agents). A child runs in Auto; its settings trust its folder and
    turn off Agent View on start, the feedback survey and tips, so with its
    onboarding done nothing shows before its first turn. A send is a
    bracketed paste, a 250 ms pause and Enter; a stop is one Escape, which
    ends the turn and leaves agy running; Ctrl+C is never sent. agy holds a
    long MCP call in its turn rather than moving it to the background, so a
    child's `agents_wait` answers at once (`guidance::ANSWERS_AT_ONCE`).
  - Setup and `floti doctor` list it with its version and sign-in, and an
    unfinished setup as a problem fixed by running `agy`. agy starts every
    hook as `cmd /s /c` with no `/d`, so a cmd AutoRun the user set runs
    before each hook; on Windows, with agy installed, doctor warns of one
    (`CommandShell::system_auto_run`, reading `HKLM` and `HKCU`
    `Software\Microsoft\Command Processor`; Unknown on other OSes).
- Every backend resumes in the directory history recorded, with the command
  its descriptor names (`resume_command`, protocol 4.6): `claude --resume`
  for Claude Code, `codex resume <id> -C <folder>` for Codex,
  `agy --conversation <id>` (in the folder, with the mode given again, as
  agy keeps none) for Antigravity, `pi --session <file>` for Pi, each with
  this launch's hook, tools and rules. agy runs no SessionStart on a resume, so a resumed launch knows its
  id from the resume itself. Claude Code's transcripts are found by
  scanning `projects/*` for `<uuid>.jsonl`, never by deriving a path; Codex's
  by walking `$CODEX_HOME/sessions/<year>/<month>/<day>` for
  `rollout-<time>-<id>.jsonl` and `rollout-<time>-<id>.jsonl.zst`
  (`agent/codex/history.rs`), compacted ones included, read only. Codex
  compresses older rollouts in place to Zstandard; `agent/codex/lines.rs`
  streams either kind a line at a time, decoding the compressed one with
  `ruzstd` (pure Rust) and checking each frame's checksum. Where an id has
  both, the plain one is read: it is whole while the compressed one may
  still be being written. A message is named by its line's place in the
  file, which compression does not change, so a rollout compressed between
  two passes keeps its one row, its prompts and its archived messages. A
  rollout that cannot be read (a compressed one cut short or corrupt) is
  left out of the pass with the reason in the host's log, and the pass goes
  on. Antigravity's are `brain/<id>/.system_generated/logs/transcript_full.jsonl`
  in its state root (`agent/antigravity/history.rs`, the hook's
  `transcriptPath`), one step a line, streamed a line at a time through the
  same reader: a `USER_INPUT` step is a prompt, a `PLANNER_RESPONSE` an
  answer (a `CANCELED` one is what was said before an interrupt) with a
  marker for each tool call, and a tool's output is nobody's turn. A resume
  grows the same file. A line that is not a step is skipped and counted in
  the host's log. agy's `conversations/<id>.db` is never opened. A
  conversation's folder is the first of its `WorkspaceURIs` in agy's
  `cache/conversation_metadata.json`, the folder agy started in, as a native
  path; the rest are its `--add-dir` folders, Floti's launch folder among
  them, and are never read. agy writes that entry when it creates the
  conversation and rewrites the whole file, so it is read whole under a cap,
  and one caught mid-rewrite keeps the last good read until the next pass.
  Where it names none, the pass takes the folder Floti first launched the
  conversation in, from its session row; with neither, the conversation is
  listed under no folder (`UNKNOWN_FOLDER`, an empty `project`), which
  History shows as Unknown and never guesses, and the host refuses to
  reopen it in one sentence. A conversation listed under no folder is read
  again on a later pass once either source names one, though its transcript
  has not changed.
- Whether a conversation can be reopened is its backend's call, by its id
  (`HistorySource::holds`), not whether the path the index saved is still a
  file: an agent moves or compresses its records between passes, and its
  own resume finds them by id (`codex resume <id>` finds a compressed
  rollout and reads the folder it recorded; agy holds one while its
  transcript or its own store is there). The host refuses a resume in one sentence when the folder it
  ran in is gone or the backend no longer holds a record of it, and History
  says why a row cannot be resumed (`unresumableSentence` in
  `ui/src/lib/historyPalette.ts`).
- History indexes every backend that keeps history, one pass each into the
  same tables of `floti.db`, each row naming its backend (`backend`); a
  backend's pass writes and forgets only its own rows and archive cursors,
  and every read lists them all together. A backend with no prompt record
  (Codex, Antigravity, Pi, OpenCode) has its prompts read from its transcripts. Where a
  conversation can go back and on another way (`HistorySource::branches`), the
  archive drops the messages it went on without. A
  conversation's id is the one its first report names (Codex's and
  Antigravity's from its hook's record), kept as the one it started in.
- A pass reads only what a changed record gained (`history/reading.rs`):
  the host keeps, in memory and until the record has been quiet for half an
  hour, the place after its last whole line, the 256 bytes before it and what
  the next lines need. A record that shrank or whose bytes there differ, a
  compressed one and one nothing is kept of are read from their start, and so
  is one a later line takes something back from (Pi's other way, a Codex
  prompt the TUI shows after the model was given it). Records are streamed,
  never held whole. OpenCode's copies are rewritten, not added to, and are
  read whole.

## Agent config

- Every agent's config directory (`~/.claude` for Claude Code) is read-only to
  Floti, but for the two files of Pi's that its page and tools change; the
  agent's own commands (`/config`, `/mcp`, `/hooks`, `/agents` for
  Claude Code) edit it. What composition reads of it - the scopes and trees a
  template imports from, and the view of what a profile composes - is
  `config:scopes`, `config:tree` and `config:effective`
  (`crates/host/src/agent_config`), none of which writes. A Files-view
  save or restore at or under a backend's config folder or global config
  file (`AgentConfigFolders`, from each backend's own `agent_config`), as
  spelled or where its links lead, is refused naming the agent's own commands, and a file's panel shows those
  files read-only (`FileView.readOnly`). The transcript
  archive copies into the host's `floti.db`, and never writes there. Copying `desktop.db`'s archive into
  `floti.db` writes neither the agent's config nor `desktop.db`, and logs
  counts, never a message. What a launch needs (agent
  tools, settings, composed instructions, overlays) is a per-launch file under
  the data directory, never a write into the agent's config.
- A folder is written in Claude's shape (`CLAUDE.md`, `.claude/`) or the
  shared one (`AGENTS.md`, `.agents/skills`), or both, and a launch composes
  either (`agent/workspace.rs`). Everything that shows what a folder holds
  reads both: the scan's inventory (`workspace/discovery/inventory.rs`, its
  `agentsMd` and `agentsDir` since protocol 4.2), the project pane, the config
  scopes (a folder with either shape's files is a scope that exists) and their
  trees (a scope's `AGENTS.md`, kind `agents-md`, and its `.agents/skills`,
  which a template import copies to the same place), and the effective view,
  which lists an overlay's `.agents/skills`, the working folder's own under
  its plugin name, and every `AGENTS.md` a launch loads. A skill folder in
  both skills folders counts and lists once, from `.claude/skills`, as a
  launch takes it; the launch warns of it only when the two are different
  folders, not one folder linked into both. None of them writes into the
  folder.
- What each program keeps in a project is its backend's to say, as
  `WorkspaceSupport.project_files` (protocol 4.11): Claude Code's `.claude/`
  (and the settings and hooks in it), `CLAUDE.md` and `.mcp.json`; Codex's
  `AGENTS.md`, `.agents/` and `.codex/`; Antigravity's `AGENTS.md`,
  `GEMINI.md` and `.agents/` (and `.agent/` and `_agents/`, which agy reads
  as the same folder); Pi's `AGENTS.md`, `.agents/` and `.pi/` (and what is in
  it); OpenCode's `AGENTS.md`, `.agents/`, `.opencode/` (and what is in it),
  `opencode.json` and `opencode.jsonc`. Discovery takes a folder as a project
  for `.git` or any of those at its top level, from every backend the host
  runs (`discovery/inventory.rs`, `AgentProjects`), and never lists inside a
  marker. The inventory carries one `BackendInventory` for each backend with
  any of its files there, in the host's order: those files, and the skills,
  commands and subagents a session on it would be given, counted by the parts
  it takes (null where it takes none). The project page shows one
  Configuration group per entry, a file another backend's group lists too
  marked as shared with it (`AGENTS.md` and `.agents/`, Codex's and
  Antigravity's), and a host before 4.11 (no `backends`) the
  Claude-shaped flags it always had. Its Start names the backend
  `agents:list`'s `startsOn` gives: the host's own launch order with what
  the disk shows is installed and set up, asking no program whether it is
  signed in (`Hosted::listed_start`, `server/hosted/launch_backend.rs`); the
  start reads the sign-in and takes the next ready program where it must. A config scope exists when
  a folder holds any backend's project files at its top
  (`agent_config/tree.rs`, `project_scope`, from
  `ConfigAgents::project_markers`), never a list of its own.
- Composition reads every backend whose config source says where it keeps
  its config (`ConfigAgents`, `agent_config/agents.rs`): Claude Code's
  `~/.claude`, Codex's `$CODEX_HOME` (`agent/codex/config.rs`, which lists
  its `AGENTS.md`, `config.toml`, skills, prompts, agents and rules and opens
  no credential) and Antigravity's state root (`agent/antigravity/config.rs`,
  which lists its `settings.json` and `keybindings.json` and, in a project,
  `AGENTS.md`, `GEMINI.md` and each `.agents` folder's skills, rules,
  `mcp_config.json` and `hooks.json`; never `antigravity-oauth-token`, a
  plugin's folder or any `auth.json`), and OpenCode's
  `~/.config/opencode` (`agent/opencode/config.rs`, which lists its
  `AGENTS.md`, `opencode.json` and `.jsonc`, `cli.json`, agents, commands,
  skills and plugins and, in a project, `AGENTS.md`, `CLAUDE.md`, the config
  files, `.agents/skills`, `.claude/skills` and `.opencode`; never
  `service.json`, `auth.json` or the database). `config:scopes` lists each one's own folder as a user scope
  naming its backend (`ConfigScope.backend`, protocol 4.12), then the
  profiles' folders once; a project's tree is every backend's listing of it,
  each file once. `config:effective` is the view a launch on the backend the
  request names would be given (`EffectiveViewRequest.backend`; the first with
  config when it names none), from that backend's `ConfigSource::effective_view`.
  Codex's view keeps, from the moment a `config.toml` is parsed, only the
  settings on an allow-list (`SHOWN_SETTINGS`) and each MCP server's name with
  its `command` or `url`, since secrets can sit anywhere in that file.
  Antigravity's parses `settings.json` and each `mcp_config.json` into types
  with a field only for what is shown: the settings on its allow-list
  (`agentMode`, `agentViewOnStart`, `sharedServer`, `showFeedbackSurvey`,
  `showTips`; never `sandboxProxy`, `trustedWorkspaces` or `permissions`,
  the last of which only a launch reads),
  and each server's name with its `command` or `url`, never its `headers`,
  `env` or `args`. Its view is the skills and the `AGENTS.md` and
  `GEMINI.md` of every folder agy walks from the working folder to the
  repository's root, an overlay's that the walk does not reach, and the
  walk's MCP servers, the nearest's first.
  OpenCode's keeps of a config file the settings on its allow-list and each
  server's name with its program or `url`, never its arguments, `headers` or
  `environment`. Its view is the user's and the working folder's skills,
  commands and agents, each overlay's `.agents/skills`, and the instructions
  OpenCode reads itself: its own `AGENTS.md`, else `~/.claude/CLAUDE.md`, each
  folder's from the user's down, and the files a config's `instructions` names
  one by one.
  A template import copies a file of an agent's own folder to where that
  agent keeps it in a project (`ConfigSource::in_project`: Codex's skills to
  `.agents/skills`, its agents and rules to `.codex/`), a project's file
  where it is, and never a credential. A file the agent's source keeps out
  (`ConfigSource::kept_out`), the user's own Codex `config.toml`, is left out
  with a problem line saying why; a project's `.codex/config.toml` copies.
  Antigravity's `settings.json` is kept out too, and its key bindings have no
  place in a project. A project's file an agent keeps out of templates
  (`ConfigSource::kept_out_of_project`), Antigravity's `mcp_config.json` in
  any `.agents` folder, whose servers' headers and environment can hold
  tokens, is left out the same way, as are OpenCode's `opencode.json` and
  `.jsonc`, its own and a project's. The profile editor
  shows Subagent and MCP only for a backend whose launch applies them, Claude
  Code alone, and asks the prediction of the chosen backend.
- A workspace has two layers (`agent/workspace.rs`). The portable one,
  instructions (`CLAUDE.md`, `AGENTS.md`) and skills (`.agents/skills`),
  reaches every full backend, from the workspace's overlays and from the
  session's own folder. Everything else is one agent's own and reaches that
  agent alone, untouched: Claude Code's `.claude` (skills, commands,
  subagents, workflows), Codex's `.codex`, Pi's `.pi`, Antigravity's
  `.agents/plugins`. A launch on any other backend names those parts in
  `notTaken` and still starts.
- Each adapter says how it takes the portable layer
  (`AgentBackend::portable`): skills as a folder its agent is pointed at, or
  as the skill index (each skill's name, description and `SKILL.md` path)
  composed into its instructions. The composed instructions are the same for
  every backend (`launch_instructions`): every instruction file of the
  overlays and the session's folder that the agent does not read itself
  (`WorkspaceSupport.instructionFiles`, from its working folder up), each
  once; then the skill index, for an agent that takes skills as text; then
  the Floti agent's body; then Floti's own sections. Claude Code reads both
  files itself and takes skills as plugin folders, the session's own
  `.agents/skills` in one of their own, which Claude Code does not read. That
  one is the folder's own, not a project composed in, so a launch's
  `overlays` (the launch notice, `session_detail`) does not name it.
- `WorkspacePart` takes no name it does not know, so the host tells a
  connection only the parts its agreed protocol has: the welcome's backends
  and a launch's or restore's `notTaken` leave out a part a newer minor
  added (`WorkspacePart::known_at`; the 4.4 parts for a 4.3 client).
- The welcome's backends are the host's adapters in its order (Claude Code
  first and the default, the shell after), and each descriptor names the
  models a launch can pick, the effort levels it takes and whether it has
  Auto. A host before protocol 4.4 names none of the three; the desktop reads
  that as no model offered, no effort and no Auto (`welcomeWithChoices`).
  `agents:list` (protocol 4.7) carries the same descriptors as they are when
  it is asked (`installed`), so an program updated since the connection
  was made offers its new models; the desktop's launchers take them from
  there, and from the welcome for an older host.
- An effort is a word its backend defines, spelled as the agent's own option
  takes it (`EffortLevel`, protocol 4.7): Claude Code's five for every model,
  Codex's from its catalog per model. A descriptor's `efforts` are the
  backend's levels, lowest first, and `modelEfforts` narrows them per model;
  a model it does not name takes `efforts`. A launch naming a level its
  model lacks is refused in a sentence.
- A descriptor may name each model's provider (`modelProviders`) and the
  user's favorites (`favoriteModels`), both from protocol 4.39 and left out
  where the agent does not say (`AgentBackend::model_providers`,
  `favorite_models`). The model pickers of the desktop and the phone list by
  one set of rules (`modelList.ts` in core): without providers they group by
  the part of the id before `/` where every id has one, and otherwise not at
  all.
- No launcher and no host prefers one program. The default program is
  the host's `defaultBackend` setting (Settings > Sessions, kept by each host
  since the CLIs installed differ by computer, Claude Code out of the box).
  The host resolves every launch in one order (`launch_backend` in
  `server/hosted/launch_backend.rs`): the backend the launch names, else its
  profile's, else, of the agent backends with the default first, the first
  that is Ready, then the first whose sign-in could not be told, else the
  first adapter, whose launch then says what is missing or lets the person
  sign in. One that is missing or signed out is never chosen for a launch
  that names none.
- Whether a backend can run here is one answer
  (`agent/availability.rs`): Ready, SignedOut, Missing or Unknown, from the
  executable a launch runs (the chosen one where it is still there, else the
  one the backend finds) and the backend's own sign-in check, never a
  credential. A backend with nothing to find or no sign-in to check is
  Ready. It is read when asked and never kept, so an install or a sign-in
  after the host started is seen at once: setup and doctor, setup's
  `installed` (with the version answered), the host's launch order,
  `agents_available` and a child's start all read it. A launch that names no
  backend - a project's Start, the tree's `+`, a project page, a profile on
  Default, a plugin's session, the desktop's plain start - sends none and
  takes that order; an agent's own list of backends still narrows what its
  start can run on. A plugin's session dialog names the program the order
  chose and its program, and a yes starts that one.
- The launchers' installed list never waits on a program. `agents:list`
  names the backends the host has (`found`, protocol 4.15): each whose
  executable is there, the chosen one where the user chose one, read from
  the disk alone (`Hosted::found_backends`), so a program that is slow to answer
  `--version` or is not signed in is still listed; its version and sign-in
  are Settings', doctor's and setup's to show. The listing starts a due
  catalog read and does not wait for it. The window keeps each host's last
  answer (`renderer/src/app/host/agents.ts`) and gives it to a launcher at
  once, reading it again behind each ask, on each connection and on
  `agents:changed`; a read that differs is told on `agents:changed` with no
  names, so whatever offers the programs or their models (the dialog, the `+`
  menu, Start, the profile and agent editors, and the phone's sheet, which
  hears the host itself) asks again while it is up. The host tells the same
  with no names once a program has answered with other models or levels than it
  was offered with (`AgentBackend::tell_choices_read`). For a host before 4.15
  the window narrows by `setup:status` as before. `setup:status` itself runs a
  program's `--version` only when the file it runs changed (`KeptVersion`), and
  its sign-in check each time.
- What stands beside a session is found in one picker (`app/picker`): the
  arrangement's host's sessions, terminals, artifacts, projects and the files of
  the project in front, ranked by the finder Ctrl+P uses, and this PC's web pages.
  The profile editor's Default names the program it means.
- The launcher's Backend picker (Ctrl+N's) lists the agent backends of the host it starts on, in
  the host's order, and shows only with two or more; it chooses the
  person's pick, then the profile's backend, then the default program with
  no agent, then the first offered, so a default the host lacks falls
  through (`resolveLaunch` in `ui/src/lib/launchAgent.ts`). A reopened
  conversation is sent with the backend that ran it, whatever is picked.
  Model, Effort and
  Permissions offer what the chosen backend's descriptor takes: its models
  (a model it does not list is kept, since the host passes any on), the
  chosen model's effort levels (`effortsOf`), and Plan, Ask, Accept edits,
  Don't ask and Bypass, then Auto where it has Auto. A value it does not take
  is shown and sent as Default, and so is a level the model chosen lacks;
  the profile editor and the agent form drop a level the model changed to
  lacks.
  With no descriptor (no backends listed, or `agents:list` still read or
  failed) the launcher and the profile editor offer Default and the five
  modes only: no model, effort or Auto is assumed.
- A profile names the backend its sessions run on (`Profile.backend`, protocol
  4.4; `profiles.backend` in both databases); none is Claude Code. A launch
  that names no backend runs on its profile's. The profile editor offers the
  host's backends and that backend's lists, and shows Subagent and MCP, which
  only Claude Code reads, for Claude Code alone; a value they hold is kept
  while hidden. A 4.3 client knows no backend: a profile it saves keeps the
  backend the host has stored for it, and a new one has none.
- A profile keeps a model and an effort for each backend (`Profile.models`
  and `efforts`, protocol 4.10; `profiles.models` and `efforts`, JSON by
  backend id, in both databases). `model` and `effort` on a `Profile` are
  its own backend's entries, the profile's backend or Claude Code when it
  names none, for a 4.9 client; a draft without the maps changes only its
  own backend's entries and keeps the rest. The editor shows the chosen
  backend's and keeps each backend's while another is shown, and a profile
  document writes one value when only its own backend has one and a mapping
  by backend otherwise. A launch on a backend takes that backend's entries
  and no other's, fresh, resumed, restored or as a child
  (`composition_of`). The launcher sends what it chose for the backend it
  runs on; the host still narrows `chosen` against the launch's backend
  (`narrow_chosen`): a model only another backend lists gives way to the
  profile's for this one, and an effort the model lacks to the profile's
  where the model takes it, else none. A model no backend lists was typed
  by hand and is passed on. Picking a conversation to resume locks the
  launcher to the backend that recorded it.
- The host answers `session:notTaken` (protocol 4.4): the parts a launch on a
  backend with a profile would leave out of the profile's projects, as a
  launch's `notTaken` names them. The desktop does not ask it and shows
  neither: a launch says nothing about the parts it leaves out.
- A session's row, its Details and History name the backend that ran it
  where it is not Claude Code, and History's preview names it always, with
  the command it resumes with (`resumeCommand`). An
  agent file's command line, run on the plain backend, wears the terminal
  glyph and names no program; it has a state only while its program reports one
  over OSC 7501.

## Processes and ports

- The process-and-ports pass costs about half a second, so it runs only while
  a session's Details is open or a `session_detail` call is waiting, every
  4s, in the host (`server/features/resources.rs`). Passes never overlap.

## Files

- Files is a panel, one per project and host (`{ kind: 'files', root, host? }`), and
  its tree keeps its open folders while it is closed (`app/files`).
- A file's panel writes through `content:write`, and puts back a snapshot
  through `content:restore`. The host saves any file the view reads as text
  (the view offers Edit for a markdown note): snapshotted first, refused on a
  hash conflict, scoped to the deepest folder Floti knows that holds the file.
  `ContentGuard` (`workspace/content/guard.rs`) refuses a relative path, a
  binary file, an agent's config and anything under `repos`, `.git`,
  `node_modules`, build output and the rest of its list. `files:read` says
  why in `readOnly` where a save would be refused, and Edit is not offered
  there. Everything else in the view is read-only.
- A note's text does not wait for the folder it is in. `content:document` answers
  with the `[[links]]` and code colours the host has at hand, and the view asks
  `content:render` for the rest, which first walks the folder when it has to.
- Where a note's links lead is the host's one answer, for the desktop and the
  phone. A `[[link]]` is looked for among the files beside the note, by file name
  and by the `name` in a note's frontmatter, then in the known folder the note is
  in. An ordinary link is a path from the note's own folder on. The host names the
  file in a data attribute it writes after sanitising (`data-wikilink-path`) and
  in the render's `links`, and only one Floti opens: a credential is nothing
  there, and a path on another computer (`//server`) is never looked at. A folder's
  index has every note in it and at most 5,000 files of other kinds
  (`content/tree.rs`).
- One file is read wherever it is on the host's computer
  (`workspace/reading.rs`), but for one that holds an agent's or GitHub's
  credential or a key of Floti's. It is read as part of the deepest folder the
  host knows that it is in (`workspace/roots.rs`: a scanned project, a profile's folder, a hosted
  session's working directory): what its path is told from and git compares
  it with. One in none of them is read as part of the folder it stands in: it
  shows its full path, has no git marks and no Edit, and that folder is
  watched for the files in it and not below. A folder the host does not know is
  listed too, and searched by the names of its files only. Changed lines are the working tree against `HEAD`, said
  as that and never attributed to a session: git does not know who made a
  change. Only what is on screen is watched, and the window tells each host
  the whole set (`files:watch`).
- Windows tells of a file's writes only once its writer closes it, so the host
  also looks each second at the files a client has read in a folder it watches,
  and tells of one that changed (`workspace/files/watch.rs`). That is how the
  output of a command an agent runs in the background grows on show: its file
  is the one the agent's record names (`BackgroundTask.output`), opened as any
  file is.

## Agent worktrees

- A project's agent worktrees (`worktrees:list`, `worktrees:remove`, served by
  `server/features/worktrees.rs` over `workspace/worktrees.rs`) are the folders
  `git worktree list` gives under `<repo>/.floti/worktrees` and no other
  worktree of the repository. The project must be one the host knows (a
  scanned project, a workspace or a profile's folder; a hosted session's working
  directory does not make one). A removal is `git worktree remove` without
  `--force`, never a recursive delete, and keeps the `agent/<name>` branch. It
  is refused, in the answer and with the worktree left as it is, for a folder
  that is none of the project's agent worktrees, for one a running session
  works in (naming it) and for one with uncommitted changes (modified or
  untracked). Whether a worktree has uncommitted changes is `null` when git
  could not be asked, never "clean". The project page of a folder on this PC
  lists them as its Agent worktrees section (`LocalProjectPane`, read when the
  page opens, after a removal and when a session in the project starts or
  ends) and Remove asks nothing first, because the host already refuses what
  would lose work and says why on that row.
