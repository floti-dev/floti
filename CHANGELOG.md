# Changelog

What each release changed **for somebody using Floti**. One section per version,
newest first, and `.github/workflows/release.yml` publishes the section matching
the version being released as the release body.

Not a commit log. The commits are one click away under "Full changelog" on every
release page, and they include the checks, the fixtures and the refactors - all
of which matter to whoever works on Floti and none of which a person downloading
an exe has any use for. Deriving this from `git log` was tried through 0.4.0 and
produced fifty-nine lines, most of them naming probe ids.

A version with no section here does not release: the workflow fails rather than
publishing an empty body, because the step a person can skip is the step that
gets skipped.

## 3.8.0

**Speech dictation**

- Speech dictation is one thing now, with one switch. It leaves out slips and
  follows corrections such as "scratch that" by itself, in English. Other
  languages are written down as they are heard. In a message box, the words it
  changed are underlined until you edit or send them.
- It is faster and lighter: the separate language model is gone, and its files
  are deleted from your disk.
- If you had dictation on, it stays on. The new files download by themselves, and
  you can go on dictating meanwhile.

## 3.7.0

**Speech dictation**

- Talk instead of typing, in a session's chat, in its terminal and in the phone
  app. Hold the key to talk, or press it once to start and once to stop: Right
  Ctrl on Windows, Right Option on macOS, or a key you choose.
- It runs on your own computer, so what you say is not sent to a service. Speech
  from the phone goes to your computer and is written down there.
- Improved dictation tidies what you said. It leaves out slips and follows
  corrections such as "scratch that". Use original brings back your own words.
  It works in English, and uses more memory while you dictate.
- Custom words teach it names and words it gets wrong.
- It is off until you turn it on in Settings > Speech dictation, which
  downloads what it needs. It runs on Windows, Linux and Macs with Apple
  silicon.

**Settings**

- Settings has a new layout with shorter words, and a search that finds a
  setting and lets you change it right there.

**Restart**

- `floti restart` restarts Floti and keeps your sessions running. Agents can
  restart it too, and a message says which session did.

**Phone app**

- Opening the app after a while away connects at once, and goes straight to the
  computer when both are on the same network.
- This release needs version 0.3.0 of the phone app. Update the computer
  first, then the phone.

## 3.6.0

**Panels and groups in place of tabs**

- Sessions, files, web pages, terminals, artifacts and plugin pages open in
  panels you put side by side. Drag a panel by its header to move it, drag a
  divider to resize, or drop a file or page on another panel's header to keep
  both in one. Each session remembers its own layout.
- Groups keep sessions you work on together. Drag a session onto another, or
  from the sidebar into a group. Groups are kept on the computer that runs the
  sessions, so they are there on your other devices too.
- Minimize a panel to a strip along the bottom, zoom it to fill the window, or
  float it in a window of its own on another screen.
- Press Ctrl+Space (Ctrl+Shift+Space on macOS), then another key, to move
  between panels, split, minimize and more. Wait, and the keys are listed.
  Ctrl+Shift+Down and Ctrl+Shift+Up go through your groups and sessions. You
  can change these keys in Settings.
- Your open tabs are brought over to panels the first time you start this
  version.

**Sessions as a chat**

- Every session has a Chat view beside its Terminal, for Claude Code, Codex,
  Antigravity and Pi. Send messages and pictures, use slash commands and answer
  most permission prompts from it. Choose which view new sessions open in under
  Settings > Sessions.
- Beside a wide chat you see what needs you, the to-do list, changed files,
  artifacts, running commands and child sessions. Changed files opens the diff
  of each edit, those of child sessions included.
- Send a waiting message to the agent at once with Send now. One you cancel
  comes back into the message box.
- Your own messages stand on your accent color, or a color you choose.

**Pi**

- Floti runs Pi (tested with 1.11 and 1.12) beside Claude Code, Codex and
  Antigravity, with chat, History, resume, profiles and Floti's tools. Set up
  its providers and local models on its page in Settings.

**Artifacts and sharing**

- Sessions can make artifacts: reports, charts, mockups and other pages that
  Floti keeps with every version. They open beside the session and are all in
  Artifacts. Ask for changes sends your note back to the session.
- With Share web pages on and Tailscale installed, a session's local web pages
  open on your other devices. You or an agent can also make a public link to a
  page or an artifact. What is public is marked until you stop it. Sharing is
  off until you turn it on in Settings > Hosts.

**Sessions**

- A session says Waiting while something it started is still running, instead
  of Idle.
- A session that crashes stays where it was, says so, and can be resumed. After
  a restart, child sessions come back under the session that started them.
- Terminals no longer garble their text after a restart or with many open. Plain
  terminals are listed in the sidebar and come back after a restart.
- Choosing a model has search, favorites and groups by provider.
- Antigravity sessions keep the permissions you saved in Antigravity.

**What agents can do**

- Ask an agent to arrange panels and groups, find and resume sessions, change
  settings, or manage profiles and plugins. Floti shows what it changed, with
  Undo for its changes to your layout and settings.
- Agents can read any session's conversation, running or past.

**Look**

- Floti is neutral black by default, with quieter buttons and rounded panels.
  Themes and accents work as before, and a theme you chose stays.
- The whole ship is in the app. The icon is still the dragon.
- Right-click text to fix its spelling, cut, copy and paste.
- Any file on the computer opens, inside a project or not, except files that
  hold sign-ins. Links between notes open, and resting on one shows a preview.

**Plugins**

- A plugin's tools can leave links in the session that uses them. They are
  listed beside the chat, and names such as an item's ID open the page.

**Updates**

- `floti update` closes an open Floti desktop and opens it again when it is
  done. `floti update --preview` installs a preview.

**Phone app**

- This release needs version 0.2.0 of the phone app. Update the computer
  first, then the phone.

## 3.5.0

**Ready for the phone app**

- This release has everything a computer needs for Floti's phone app: see and
  start sessions, read them as a chat, send messages and pictures, answer
  permission prompts, and open plugin pages. The app itself is not published
  yet; it comes to Android and iPhone separately.
- Settings > Devices > Add a phone shows a code. Scan it with the app and the
  phone is connected, with no SSH server, address or password to set up. The
  same page lists your phones and removes them, and `floti phone add`, `list`
  and `remove` do it from a terminal.
- "Reach this computer from anywhere" lets your phone connect from any
  network. It is off until you turn it on or add a phone by a code. The
  traffic goes directly or through a relay, which cannot read it, and you can
  use a relay of your own.
- Your phone can be notified when a session needs you or finishes, with Reply,
  Allow and Deny in the notification. Choose the level for all sessions in
  Settings, or for one by right-clicking its tab. By default your phone is
  notified only while it is where you last used Floti.
- Ask an agent to notify you, for example when the tests pass, and it does.

**Remote computers**

- Opening a computer you have connected to before takes one login's wait
  instead of two.
- After a sleep, an unlock or a change of network, Floti reconnects at once,
  and otherwise waits at most 15 seconds between tries.

**Sessions**

- A message to a Codex or Antigravity session that is still starting waits
  until the session is ready, instead of answering its start-up menu.
- Codex and Antigravity sessions no longer show as working after the host
  restarts while they are idle.

**Updates on Windows**

- A small window shows the update's progress while Floti is closed for it, and
  Floti opens when it is done.

**Look and wording**

- Floti has a new icon: the dragon, white on dark.
- Labels, descriptions, dialogs and errors are shorter and plainer.

**Also**

- History writes far less to the disk while Floti is open.
- Plugins can mark a page as made for the phone, with plugin SDK 2.1.0.

## 3.4.0

**Antigravity**

- Floti runs Antigravity (`agy`, tested with 1.6) beside Claude Code and
  Codex. Start it from the + menu, a launcher, a profile or a role. It works in
  every permission mode, with your rules, Floti's tools, and your workspace's
  instructions and skills, as the other two do.
- Antigravity conversations show in History and resume in the folder they
  were started in. Antigravity sessions started outside Floti show in the
  Sessions pane, and its projects and configuration show on the project page
  and in profiles and templates.
- Any session can start an Antigravity session as a helper, and an
  Antigravity session can start helpers on any program. Settings,
  `floti setup` and `floti doctor` list Antigravity with its version and
  sign-in, and the launchers offer its models with each model's effort levels.
- Antigravity shows its own mark on tabs, session rows and launchers.
- An Antigravity session started in a repository inside a workspace gets the
  workspace's own MCP servers.

**Starting sessions**

- The + menu and the launchers list every installed program as soon as they
  open, instead of waiting on each program's version and sign-in checks.
- A program newer than the versions Floti was tested with is noted only in
  Settings, `floti setup` and `floti doctor`, never when a session starts.

**Names**

- Floti uses two names everywhere: a role is a saved set of instructions
  ("Role session" in the + menu, Roles in the rail), and a program is the
  agent that runs it, such as Claude Code, Codex or Antigravity.

**Agents**

- When your rules refuse something an agent tried, the agent is told why:
  what it tried, and the rule or permission mode that refused it.
- Agents can run a long command, such as tests, a build or a dev server, in a
  terminal you can watch, through Floti's agent tools. This works inside
  Codex's and Antigravity's sandboxes, where Floti's shell commands cannot
  reach Floti, and it runs without asking unless one of your rules says
  otherwise.
- Agents are told to use Floti's tools before its shell commands.
- Codex and Antigravity no longer get a stray `@AGENTS.md` line from a
  `CLAUDE.md` that only points at `AGENTS.md`.

## 3.3.1

**Updating from 3.1**

- Updating from 3.1 no longer leaves the app unable to reach its host. The
  host waits to update itself until the app on the same computer can update
  with it, and an app an earlier update left behind is updated for you: quit
  Floti and it opens again on the new version.
- Finishing an update keeps your sessions running. On macOS, re-registering
  Floti's background service could stop every session.
- An update no longer says it "could not put its floti and Node in place"
  when the host was only slow to answer.

**macOS and Linux**

- Sessions get your login shell's PATH and environment, so tools from
  Homebrew, `/usr/local/bin` and version managers are found again.
- The host no longer hangs at start on a keychain prompt. It asks the
  keychain only when a plugin needs a secret, and Settings, the plugin's page
  and `floti doctor` say when it is waiting for you to answer the prompt.
- When the host's background service is stopped, your sessions are handed to
  the next host instead of ending.

**If an update stopped your sessions**

- Their conversations are still there: open History and resume them.

## 3.3.0

**Codex beside Claude Code**

- Codex runs as a session next to Claude Code. Pick it in the launcher's
  Backend picker or make it a profile's backend. Launchers offer every agent
  CLI you have installed, and each host keeps a default for launches that
  don't name one.
- Model and Effort list what your Codex offers, read from Codex itself, and a
  profile keeps a model and effort for each agent.
- Codex conversations show in History, resume, and come back after a restart.
  Codex sessions you started outside Floti are listed too.
- Codex projects show as fully as Claude Code ones. The profile editor and
  template import read Codex's own config, without showing or copying any
  secret.
- Your permission mode and rules work the same way for both agents, and
  agents can start Codex children as well as Claude Code ones.

**Agents working together**

- Sessions can message each other, whoever started them and whichever agent
  each runs. A message waits until the other session can take it, never
  types over you or into a prompt, and says which session sent it. Restart a
  session started before this version to give it the new tools.
- Claude Code background sessions show as Background, with Open and Stop.
- A tab you haven't named shows its agent's title for the session.

**Terminal**

- Dictation tools like Wispr Flow paste into terminals.
- Terminals redraw themselves after sleep, unlocking the screen, or a lost
  graphics context. If one ever looks garbled, Redraw terminal in the command
  palette fixes it.
- Typing and output no longer stall behind git or other slow work when you
  switch back to Floti, and each terminal is the right size straight after a
  reconnect.

**Browser**

- Sign-in popups, such as two-factor prompts and account pickers, open as
  popups instead of new tabs, and the page that opened one gets the keyboard
  back when it closes.

**Window and updates**

- Clicking a tab no longer opens the sidebar. Only the rail icons open it,
  and it stays open until you close it.
- Updating Floti brings this computer's host to the same version and carries
  your sessions over.
- Plainer wording across setup, the launcher, Settings, History and the
  browser.

## 3.2.0-preview.2

A preview, not a release: nothing offers it as an update.

**Codex**

- Effort offers the levels the chosen model has, read from Codex itself,
  including those past max such as ultra. Claude Code keeps its five. A
  profile or agent keeps whichever level you pick.
- After you update Codex, the launcher lists its new models the next time it
  opens, with no restart.
- The launcher no longer says which parts of a profile's projects a backend
  will not take.

## 3.2.0-preview.1

A preview, not a release: nothing offers it as an update.

**Codex**

- Codex runs as a session beside Claude Code. Pick it in the launcher's new
  Backend picker, which shows when the host has more than one agent
  installed, or give a profile Codex as its backend. Model and Effort list
  what your Codex offers, read from Codex itself, so a model Codex adds shows
  once Codex is updated and Floti's host restarts.
- Floti's permission modes map onto Codex's own approval policy and sandbox,
  and Floti's rules apply to Codex through Floti's hook. Codex's sandbox runs
  whatever stays inside the workspace without asking, so in Ask and Accept
  edits it asks only before leaving it; the launcher says so under the
  pickers.
- A Codex session gets Floti's tools (browser, sessions, agents, Floti's
  views and plugins), your workspace's instructions and skills, and its
  status in its tab.
- Codex conversations show in History, resume from it, and come back after a
  restart, as Claude Code's do.
- A session can start Codex children, and send to, read and wait on them as
  it does Claude Code children.
- Nothing is written into `~/.codex`: everything a Codex session gets is
  passed for that launch alone. Floti works as before where Codex is not
  installed.

**Sessions**

- A session's tab, pane header and tree row show the title its agent gives
  the conversation until you name the session yourself. A child keeps the
  name its parent gave it.
- Floti's rules for a launch now reach Claude Code through Floti's hook
  instead of its command line. Claude Code's own mode and your own Claude Code
  settings still decide everything the rules leave unnamed.
- Text a session sends to its child is taken as the child's turn even when
  the child is slow to read it.

## 3.1.1

- Terminal text is drawn in the terminal's font again. In 3.1.0 every
  terminal drew its text small and spread out, one letter to a wide cell.

## 3.1.0

**Sessions and Floti's window**

- Sessions can open Floti's views for you: a file at a line, a folder in
  Files with its changed files marked, a project's page, History with a
  search typed in, or a section of Settings. What a session opens shows
  beside its tab as a preview, and the keyboard stays where you were typing.
  From a session's shell it is `floti desktop open`.
- Sessions can read Floti's settings and change them by name, also as
  `floti desktop settings` and `floti desktop set` from the shell. Every
  change shows a toast naming the session, with Undo. A session can only
  narrow what agents may reach or do and what Floti does on its own; widening
  those, and choosing the Claude CLI, the shell or how much the archive
  keeps, stay yours to change in Settings.
- When something isn't working, a session can ask Floti how it stands (the
  versions, each agent CLI and its sign-in, the hosts and how each is
  connected, plugins and their errors) and read the latest lines of Floti's
  logs, also as `floti desktop status` and `floti desktop log`. Anything
  shaped like a secret is hidden in both.
- "Sessions can use Floti's window", in Settings > Floti host > Tools and on
  by default, turns all of this off for a host's sessions.

**Settings and hosts**

- Settings that decide what a host's sessions run or may do are kept by that
  host: every window attached to it sees the same values, and they hold with
  no window open. A session changing one changes it on its own host unless
  it names another. The values this computer had move to its host the first
  time 3.1.0 starts.
- Settings lists a Floti desktop group for this device and a Floti host group
  for the host you pick, with new Programs and Tools sections. With several
  hosts or long names, the host switch is a menu showing each host's state.
  A host out of reach shows Unknown, and Secrets and Plugins follow the host
  you picked.
- A plain terminal opens in the shell its host's settings choose.

**Security**

- Electron moves to 43.8.10, and Floti's dependencies to their patched
  releases.

## 3.0.0

The first stable release of Floti 3: everything in 3.0.0-preview.1, plus what
follows.

**Getting started**

- A guided first run sets Floti up in five steps: a welcome, the host on this
  computer, your agents, a workspace to work in, and a short tour of the
  window. The agents step shows whether Claude Code is installed and signed
  in, with the line to install it, and Locate… for a copy Floti did not find.
  It ends on the home screen with your workspace selected. A first run you
  leave picks up at the same step, and Settings > Walkthrough shows it again.
- Starter is the one workspace template Floti ships: a new workspace gets
  `workspace.yaml`, an empty `repos/` and an `AGENTS.md` with its name. Your
  own templates are listed after it.
- Every empty page and list says what it is for and offers its next step,
  such as New session, New profile or New agent. Where Floti could not look,
  it says Unknown and why, with Try again, instead of saying there is nothing.

**Workspaces**

- A folder written in the shared shape, with `AGENTS.md` and `.agents/`, shows
  as configured: the project page names them, a session's effective config
  lists `.agents/skills` and every `AGENTS.md` it loads, and a template copies
  them where that shape keeps them. A `.mcp.json` counts on its own.

**Start-up and the host**

- From the first frame, start-up shows what Floti is doing while it connects
  to this computer's host, and what a step is waiting on when it takes a
  while.
- When this computer's host is older than Floti, Floti restarts it onto the
  newer floti by itself, and the sessions carry over. The status bar and the
  sidebar say the host is updating meanwhile.
- A host that can't be used is said once, in one notice with its fix as a
  button: Try again, or Update Floti for a host newer than this Floti. Lists
  wait for it, and an action you start meanwhile says at once why it can't
  run. A pinned project is no longer marked gone before its folders are read.
- The Claude Code banner shows only when the host says Claude Code is
  missing, not when the check couldn't run.
- `floti update` with nothing published yet says so instead of failing.

**Remote hosts**

- Add a host is shorter on every screen. An install that fails because no
  floti is published for that version says so, in the dialog and in
  Settings > Hosts.

**Browser**

- The address bar suggests pages from your browsing history as you type,
  completing the top match. Shift+Delete forgets a page, and the More menu
  clears the history. Pages an agent opens are not recorded.
- A thin line under the address bar shows a page loading, and each tab shows
  a spinner and then its site's icon.
- The address bar keeps the address being loaded until the page opens, fails
  or is stopped. Reload turns into Stop while a page loads, and Escape stops
  it too.
- Sign-ins survive a restart, and Google's sign-in works in the browser.
- The More and Share menus and the address suggestions open over the live
  page without freezing it, and close when you click anywhere else.
- The console stays hidden until you open it from More or with Ctrl+Shift+J
  (Cmd+Option+J), and counts warnings as warnings.
- The mouse's back and forward buttons go back and forward.

**Plugins**

- Plugins use API version 2 only, and a version 1 plugin is refused with a
  message saying so. The manifest is `floti-plugin.json`, and the plugin SDK
  2.0.0 uses Floti's names throughout; its README lists what changed.

**Look and license**

- The longship is Floti's app icon and in-app mark. On Windows `floti.exe`
  shows the icon too, and on Linux a newer floti updates the menu icon an
  older one installed.
- Floti is open source under the Apache 2.0 license, and every download
  includes the third-party notices for the code it ships.

## 3.0.0-preview.1

A preview, not a release: nothing offers it as an update.

**Workspaces**

- Harnesses are now called workspaces, everywhere Floti names them: the
  launcher, Setup, Settings, the template picker, the welcome pane and the
  docs. A new workspace is written with `workspace.yaml`. A folder with
  `harness.yaml` stays a workspace and works exactly as before, and Floti
  renames or rewrites nothing in it; where a folder has both, `workspace.yaml`
  is read. Floti says all this once, the first time it opens after the
  update.

**Pages**

- Config is removed: its page, its rail entry and its tab. Claude Code edits
  its own config - `/config`, `/mcp`, `/hooks` and `/agents`, or ask the
  session - and Floti now writes nothing into an agent's config folder: Files
  shows a file in `~/.claude` (or `CLAUDE_CONFIG_DIR`) read-only, with no
  Edit, and says who edits it. A saved layout that had a Config tab opens
  without it, and a rail that hid Config forgets it. The project page links
  to Files only.
- Profiles, overlays and templates compose sessions as before. The profile
  editor still shows the subagents and MCP servers a profile's folders give a
  session, and a template still copies skills, commands, agents and settings
  in from any `.claude` folder.
- Agents is a page of its own, after Profiles in the rail: each host's
  agents, the files in its agents folder that are not agents with what is
  wrong with them, and the shipped agents the folder lacks, each with Add.
  Open an agent to edit its fields and instructions, or its whole file in
  Source; save, rename, copy or delete it, and Undo a
  delete. A save the host refuses keeps the edit and says what is wrong, and
  a file changed outside while you edit is shown beside your edit to compare,
  reload or save over. Settings > Agents says how many agents the host has.
- History is a palette on Ctrl+H, over whatever is on screen (the command
  palette lists it too), and no longer a page on the rail. With nothing typed
  it lists the ten sessions you worked in last, each by its title, with its
  folder, when, whether it runs now, its agent and how many sessions it
  started. Type to search names, titles, prompts and archived conversations
  at once, in two counted lists with Tab between them; a folder's name in the
  search narrows to that folder. Enter resumes where it ran, or shows a
  session that runs now; Ctrl+Enter opens the whole conversation read-only in
  a tab at the line that matched, with Find, Rename, Show in Explorer and
  Resume. → unfolds a lead's children with how each ended, and F2 renames in
  place. After a crash, the restore offer's Not now keeps its sessions at the
  top of History until each is back, with Dismiss and Undo. Grouping by
  project and Resumable only are gone, and a saved layout with a History tab
  opens without it.

**Agents**

- The shipped lead, worker and reviewer get work done in fewer rounds. The
  lead sizes each piece to merge on its own, batches small fixes into one
  worker, orders the pieces by what depends on what, points its briefs at the
  project's own rules instead of retyping them, keeps waiting on its children
  while any runs, and gives each change one review whose findings go back to
  the worker that built it. The worker runs only the checks for what it
  changed and no background command that outlives a step. The reviewer
  reports everything in one review, most severe first, saying whether a user
  would hit each finding. An agents folder that already has these agents
  keeps its own; delete one on the Agents page and Add brings in the new one.

**Sessions and notices**

- A session that has ended leaves the sidebar, and its parent's tab, on
  every computer you use Floti on, a child its parent kept included. If it
  is on screen when it ends, it stays until you move away from it. Remove and
  Remove stopped children are gone with the rows they served, and History
  still lists every session. A session that ended while a computer was away
  no longer comes back there as lost with a restore offer.
- While you were away lists only the notices this computer has not shown
  yet, so opening a laptop no longer brings back the same notices every time.
  A test or build an agent runs that fails no longer raises a notice: the
  agent that ran it hears it. A notice says what happened - a child ended in
  error, couldn't start, or reported an error while it kept working - and a
  reported error clears once the child goes on working or is resumed.

**Windows**

- On Windows nothing starts the host at sign-in or at install, and no window
  ever opens for it: the host starts when Floti or a connection needs it,
  with no console, so there is no window to close by mistake. `floti setup`
  registers nothing there and says the host starts when Floti or a
  connection needs it. The logon task "Floti host" an earlier preview
  registered, which opened a console window at every sign-in, is deleted
  when Floti installs or updates, when its host starts and by
  `floti uninstall`; the host it started keeps running until its next
  restart. A task that cannot be deleted is a warning, never a failed
  install. macOS and Linux still start
  the host at sign-in.
- On Windows, the sessions running when you sign out, shut down or restart
  are offered for restore the next time Floti opens. While the host stops,
  Windows lists Floti as "Floti is saving its sessions", for at most 20
  seconds.

**Remote hosts**

- Floti and its host speak Floti protocol 4.1. A desktop or host on an
  earlier release is refused at connect with a sentence saying which side to
  update.
- Each host in the sidebar says where it stands: connecting, loading its
  sessions, reconnecting with its last rows dimmed, or can't be reached, with
  the reason and Try again, and Unknown when its sessions couldn't be listed.
  The "No workspaces" message shows only once a host has listed its sessions
  and has none.
- When your computer wakes or unlocks, Floti checks each host on another
  computer at once and reconnects one that doesn't answer within 3 seconds,
  instead of showing its sessions as live until ssh gives up.
- Adding a Windows PC as a host from another computer works with nobody
  signed in there: `ssh <target> floti connect` starts the host on that PC
  when none is running, and closing the connection leaves the host and its
  sessions running. Floti opened at that PC's desktop later connects to the
  same host. From an administrator's SSH login while you are signed in at
  that PC, it starts nothing and says to open Floti on that PC instead.

**Install and update**

- Installing Floti on Windows puts floti where the install script does,
  `%LOCALAPPDATA%\Programs\Floti\bin`, and adds that folder to your PATH, so
  another computer that reaches this one over ssh finds `floti`. On macOS and
  Linux the desktop puts floti in `~/.local/bin` and sets the host up the
  first time it starts, and again whenever it carries a newer floti. The
  desktop runs that floti from then on.
- On macOS and Linux, installing floti now puts it on your PATH: when
  `~/.local/bin` is not on it already, one line marked `# added by floti`
  goes at the end of the startup file your shell reads (`~/.zshenv` for zsh,
  bash's login file or `~/.profile`, fish's `config.fish`), and the install
  says which file it changed. On a Linux desktop a bash or sh terminal picks
  it up after you next sign in. For a shell Floti does not know, the install
  changes no file and says so. `floti uninstall` takes that line out again
  and leaves every line you wrote. On Windows, a host the desktop installs
  over ssh now gets floti's folder on its Path too.
- Installing an update no longer stops the host or ends a session: the host
  keeps running until you choose Restart host to update, which hands every
  session to the new host.
- The portable exe installs nothing and runs the floti inside it.
- Linux: the browser pane's AppArmor profile is `floti-appimage`, for
  `Floti-*.AppImage`; run the command the app shows once.
