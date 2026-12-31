# Agent tools

The host serves its sessions' agent tools as MCP over HTTP
(`crates/host/src/agent_tools`): `floti-browser` at `/mcp`, `floti-desktop` at
`/mcp/desktop`, `floti-sessions` at `/mcp/sessions`, `floti-artifacts` at
`/mcp/artifacts`, `floti-agents` at `/mcp/agents` and each plugin's tools at `/mcp/plugin/<id>`, on one port. It is the one inbound listener the host has
besides its local socket, the relay socket beside it and, while an artifact is
shared, the ones that serve what is
([ARCHITECTURE.md](ARCHITECTURE.md#sharing-an-artifact)). Main binds no
listener for them, mints no token and writes no `--mcp-config`, and never
serves `floti-agents`: only the host does.

[SECURITY.md](SECURITY.md) has the credential rules these tools sit beside,
and [PLUGINS.md](PLUGINS.md) how a plugin offers tools.

## The listener

- `127.0.0.1` only, on port 0, or on the port the sessions it takes back from
  the keeper were given. A request announcing a non-loopback `Origin`
  gets 403, and one without `Authorization: Bearer` gets 401 before its body
  is read. There is no unauthenticated route, not even a health check.
- One token per session, minted at launch, given to its agent tools and to its
  environment for `floti agent`, and revoked when it ends. The token is the
  identity, however it arrives.
- A tool family switched off has no route (404), no entry in `--mcp-config` and
  no tool. With no session holding a token and nothing a launch could be
  given, the host holds no port.
- One route of it is no tool family: `/local-models`, for the sessions of
  backends that run on local models (`agent_tools/direct.rs`,
  [ARCHITECTURE.md](ARCHITECTURE.md#local-models)). It is behind the same checks,
  takes GET too, and is granted and taken back by name as a family is.
- `floti-browser`, `floti-desktop`, `floti-sessions`, `floti-artifacts` and
  `floti-agents` take name, route, instructions and tools from
  `crates/host/src/server/browser_tools.json`, `desktop_tools.json`,
  `session_tools.json`, `artifact_tools.json` and `floti_agents.json`. Main reads the browser table
  too, for the tools it answers.
- `browserMcp`, `desktopMcp` ("Open views and change settings"),
  `artifacts` ("Create and edit artifacts"), `sessionMcp`, `sessionAgents` ("Let sessions start agents"), the four agent
  limits (`agentChildrenPerParent`, `agentSessionsPerHost`, `agentDepth`,
  `agentStartsPerParent`) and the command-children limit
  (`agentCommandsPerParent`, counted apart from the agent limits) are each
  host's own settings, kept in its `floti.db` and changed from any window
  attached to it (Settings > Agents > Session permissions and Agents); the families and
  limits follow a change on that host at once, with no client attached.
  `browserMcpLocalOnly` ("Limit sessions to localhost", Settings > Browser & files) is the desktop's, because it limits the desktop's browser pane:
  main applies it to every agent navigation, from whichever host's session.
- Agent tools are registered per launch for every backend that takes them,
  never through an
  agent's own add command or global config. For Claude Code that is a
  `--mcp-config` file in the session's launch folder under the host's data
  folder (`crates/host/src/agent/launch_folder.rs`), never
  `claude mcp add-json`. For Codex it is `-c mcp_servers.floti_<family>.url`
  overrides on its command line, the family's name with each `-` as `_`
  (`agent/codex/server_name.rs`), and the session's token in
  `FLOTI_AGENT_TOKEN`, named by `bearer_token_env_var` and never on the
  command line; each tool the launch allows up front is marked
  `approval_mode = "approve"`. For Antigravity it is
  `.agents/mcp_config.json` in the launch folder, which agy reads through
  `--add-dir`: each family under its own name, with the session's token in
  its `Authorization` header, since agy expands no variable there. The file
  is owner-only (`platform/private_files`), and each tool the launch allows
  up front is an `mcp(<family>/<tool>)` allow in the launch's settings file.
  For Pi the families are registered by Floti's extension, for Pi's own search
  to find, with the session's token in `FLOTI_AGENT_TOKEN`. Pi calls their tools
  `mcp__floti_agents__<tool>`, so a rule compares a server's name with every
  character but letters and digits as `_`.
  For OpenCode they are `mcp.servers` of the launch's inline config, each with
  the session's token named as `{env:FLOTI_AGENT_TOKEN}`, `codemode` on, so
  that the tools are called from a script (`execute`) and none is declared, and
  `pool` off, so that the connection is the session's own. OpenCode sends a
  request without the tools of a server that is still starting, so the plugin
  holds the first message for Floti's, up to 20 s, and then says in the session
  which are missing.
  A launch folder a crash left is swept at host start, and only when every
  owner is provably gone.
- What a launch may run without asking reaches it as allow rules in Floti's
  grammar, one per tool (`tool(floti-agents/agents_start)`) and one per
  command (`command(floti agent start *)`), in the launch folder's
  `rules.json`, which `floti hook` reads before each tool call
  (`FLOTI_LAUNCH_DIR` names the folder). The same folder holds `status.json`,
  the hook's record of the session's state, and for Claude Code the
  `settings.json` passed in `--settings` that runs the hook. No allow rule is
  on a command line; a deny rule, and the launch folder's own, is also
  passed as the agent's own deny flag where its spelling can say it, so a
  hook that cannot start still leaves it held.
- A session's row keeps what its launch was granted (`agent_tools`: the
  port, the token's SHA-256 and the families), never the token. A host that
  takes back sessions from the keeper binds that port again and accepts each
  token by its hash; when the port cannot be had, those sessions run on
  without tools and the log says so, naming the port only. The device that
  started a session or opened a plain terminal goes in its keeper label by
  fingerprint, so its `host:quit` ends it after a crash as before one.

## How the tools and their texts reach each agent

A session's first message is read again with every turn, so what Floti puts in
it is short, and what it says is where the agent sees it.

- **A family's instructions are one line** (at most 250 characters) saying what
  the family is for. No rule is only there, since most agents show the model
  little or nothing of them.
- **A rule an agent must keep is in Floti's own instructions**
  (`agent/guidance.rs`), which every backend's adapter gives its agent whole,
  or, when it is about one tool, in that tool's description. Each is said once.
- **How a tool is used is in its description**, the `floti` command that does
  the same included. An agent reads it before it calls the tool, and until then
  it costs nothing but on a Pi that cannot defer a tool.
- Floti's own instructions are, in order: a child's section, the ask to keep a
  title (`# This session's title`) and the rules for the tools
  (`# Floti's tools`), each for a session given the family it is about, then
  [the guide to agents](#instructions). They name the shell commands once, and
  only to a backend whose shell reaches the host (`shell_reaches_host`):
  Codex's `workspace-write` sandbox and Antigravity's refuse the host's
  loopback port, which the agent's MCP client reaches.
- **A plugin's own words come first** in its server's instructions, unchanged,
  and after them Floti's sentence on where the tools are from
  (`server/plugin_tools.rs`).

| Agent | Tools in the first message | A server's instructions | How it gets to a tool |
|---|---|---|---|
| Claude Code | their names | whole, up to a limit of its own | loads the definition with its tool search |
| Codex | none; a line for each server | the start of the first paragraph, about 250 characters | its own tool search |
| Antigravity | their names, by server | never shown | reads the definition from a file and calls it through `call_mcp_tool` |
| Pi | `session_title`, and `agents_report` for a child; a line for each other server | never shown | its `tool_search`, which declares what it finds |
| OpenCode | `agents_report` for a child; a line for each family, about 300 tokens with all on | whole | searches for it and calls it, in a script (`execute`) |

- Antigravity is not told what a server is for, so Floti's instructions say how
  it calls a tool (`tool_call_guidance`) and give a line for each server, a
  plugin's too: the first of its instructions, cut to whole sentences within
  250 characters (`summary_of`).
- Floti's extension registers each family with Pi as `deferred`, with that same
  line as its `description`: Pi lists the server by it and ranks its tools by
  it in a search. The two tools a session is asked to call unprompted are
  `direct` (`SHOWN_AT_ONCE` in `agent/pi/extension/mod.rs`). A Pi that refuses
  such a server, or whose own search is off (the Pi page's Tool search, or
  `--exclude-tools`), is given all its tools at once, as `direct`.
- Each adapter's tests hold what Floti adds to a plain session, one with no
  agent's body and no plugin, to a budget: 1,400 tokens on Claude Code, 700 on
  Codex, 1,000 on Antigravity, 1,000 on Pi and 900 on OpenCode beside the
  tools it declares, held in characters (`agent/first_message.rs`). A rule comes before the budget: when one needs
  more, the budget goes up.

## floti-browser

- An agent navigation must pass both `browserReach` and `browserMcpLocalOnly`.
- The host has no browser, so each browser call goes over `agentBrowser:call`
  to the attached client that declared `browser`, naming the caller's
  session, and that client's answer is the tool's. In Floti, main runs it
  against the browser pane (`runBrowserTool` in `main/browser-mcp.ts`,
  reached through `main/host/browser-tools.ts`). A launch is given
  `floti-browser` only while such a client is attached, and each token reaches
  only the families its launch was given (404 otherwise). A call made with
  none attached, or waiting on a client that leaves, fails at once saying no
  browser is attached. Nothing there waits on a timer.
- A tool drives the web pages its own session opened and one the user shared with
  it from the Share button, and only while the page is within `agentReach`. A
  share is one session per page, made by session id (the window never sees a
  token), never inherited by a page the shared one opens, and revoked when
  the session ends. `browser_tabs` lists all; `browser_close` closes only the
  session's own.

- `browser_navigate` also sets how a page is shown, `width` (full, tablet or
  phone) and `zoom` in percent, alone or with where it goes. Both are the page's
  own, kept in main (`main/browser.ts`), and the user's menu sets the same.

## floti-desktop

- `desktop_open` (`crates/host/src/server/desktop_tools.rs`) opens one of
  Floti's views for the user: `file` (a path and an optional line: the file
  beside the caller, scrolled to the line, or with `changes` on what the caller
  and the sessions below it changed in it, which needs no file to be there any
  more), `folder` (Files, beside the caller, on
  the known folder holding it or else on the folder itself, that folder opened,
  its changed files marked), `project` (the page of the workspace or project
  holding it, beside the caller, or Files on its repository where Floti has not
  found that project), `plugin` (a plugin's page that the caller's session has
  a link to, by the link's words or its title, beside the caller; one it has no link
  to is refused, with the latest it has), `history` (a notice whose Show opens the History palette with a search
  typed in, or with `past`, a handle from `sessions_history`, that session's
  conversation to read; it takes the user there, so it is only offered) or
  `settings` (Settings on a section, beside the caller). The
  tool's description says what each view shows.
- Paths are the host's to judge. A relative path is resolved against the
  caller's folder and folded. A file or a folder may be anywhere on the
  computer, but for what holds a credential or a key (`workspace/reading.rs`).
  Such a one, and one that is not there, is refused with the sentence saying
  why, and no window is asked: nothing opens.
  The window is told the known folder holding the path, or else the file's
  own or the folder itself, and the path (`DesktopOpen`).
- The host has no window, so each call goes over `agentDesktop:call` to one
  attached client that declared `desktop` and listens there, naming the
  caller's session, and that client's answer is the tool's
  (`server/features/agent_desktop.rs`). The window declares `desktop` on its
  own connection to each host (`renderer/src/app/host/link.ts`), so a session
  on a remote host opens that host's views in the window attached to it;
  main's link does not declare it. The window answers by tool name
  (`renderer/src/app/host/desktopTools.ts`, `app/desktopOpen.ts`).
- Which window: the one showing the caller, where a child is shown as a panel
  or a capsule; else one on the device that started the caller (for a child, the nearest session above it that a device
  started); else the one most recently in front. Ties go to the one most
  recently in front, then to the one attached longest. What each window shows
  comes from `session:focus`, which every host is told by the window, and the
  window says on it whether its OS window is in front (`active`, protocol
  4.3), when it gains or loses focus. A window that says it is behind keeps
  its sessions on screen for this choice and watches none of them for an
  exit's notification.
- What opens is shown beside the caller without moving the focus (`openFor` in
  the desktop's `app/arrangements.ts`): in the arrangement the caller is in, on
  show or not, in its reused spot, where the next one the agent opens takes its
  place until the user keeps it. The user keeps typing where they were, and a
  panel they are in is never taken: it is kept, and the new one opens beside it.
  A project's page and Settings stand there too, as panels; only the user's own
  click opens them as a page over the panels. A line is scrolled to without
  taking the keyboard. History is a palette that takes the keyboard, so the
  user gets a notice, and its Show opens it.
  While the caller is not on show, or a page is over the panels, nothing on show
  changes: the panel stands in the caller's arrangement, and the line, the
  folder in Files, the section of Settings and the notice wait until the user
  goes to it (`app/useAgentViews.ts`). The answer says that it waits.
- A launch is given the family only while a window that takes its calls is
  attached, and only while `desktopMcp` is on (Settings > Agents > Session permissions, kept
  per host, on by default). A call with none attached, or waiting on a window that leaves,
  fails at once saying no window is attached. Nothing waits on a timer.
- `desktop_settings` lists every setting the Settings page shows and
  `desktop_set` changes one or several by name (`changes`, and `host` for a
  setting kept per host). What a setting is called, what it does, its
  section, the values it takes, its default and whether it is kept per host
  come from one table in core
  (`packages/core/src/settingsTable.ts`, exported through
  `@floti/core/types`), which Settings draws its labels and hints from too; a
  core test fails when a validated setting has no entry or the values it
  takes disagree with its validator. What Floti remembers rather than what
  anyone chose (`STATE_KEYS`: the pane layout, first-run records, the hosts
  list and the like) is not listed, and no secret is a setting. Plugins'
  switches are each host's plugin state, listed beside the settings as
  `plugin.<id>.on` and `plugin.<id>.tools`, and what a plugin's own page in
  Settings sets as `plugin.<id>.settings.<key>`, set through
  `plugins:setSetting`. A plugin's secret is in no list and no session sets one.
  `session.<number>.moreStarts`, set to true, is Allow more under a session
  whose starts a limit holds, and is listed while it does.
- The host checks only a call's shape and passes both on as they are; the
  window judges and applies them (`app/desktopSettings.ts`) through the save
  the Settings page makes: this device's settings into desktop.db, a host's
  settings on the host they are for, over that host's own connection, as a
  click in Settings does, and plugins' switches through that host's
  `plugins:setEnabled` and `plugins:setTools`. A set is judged whole before
  anything is written, and may give any setting any value it takes. A value a setting does not take is refused naming the ones it
  does. One refusal and nothing in the call changes.
- Every change shows a toast in the window naming the session and what it
  changed, with Undo, which puts back every value the call changed. A set is
  written in steps that land whole or not at all (this device's settings, the
  host's own, then each plugin's switch); when one fails, what was already
  written still gets the toast and its Undo (starts that were allowed have
  none), and the answer says what changed,
  where each change landed, and what failed. A host setting and a plugin's
  switch are read and changed on the caller's own host, the one whose
  connection delivered the call, unless `host` names another the window is
  connected to. Every answer, a list, a set or a refusal, names the host it
  read or changed by its name and id. Every window attached to that
  host hears the change (`settings:changed`).
- `desktop_status` says how Floti stands, for an agent asked why something
  does not work. The host answers its own part with no window
  (`crates/host/src/status.rs`): its and the protocol's versions, each agent
  CLI's version against its tested range and its sign-in as `setup:status`
  judges it (a sign-in artefact existing, or Unknown; nothing under an
  agent's credential paths is opened), its data, config and log folders,
  each plugin with its load state and error, the families on and the
  listener's address, and the five agent limits. It then asks the window
  (`app/desktopDiagnosis.ts`) for what only the window can tell: the
  desktop's version, the hosts it knows with how each is connected and its
  last error, and where main's log is. With no window attached, or one that
  leaves or fails, the answer is the host's part, naming the parts only a
  window can tell. `floti doctor` reports the same versions, programs and
  plugins of this computer's host through the same module, from the host's
  `app:info`, `setup:status`, `plugins:list` and `settings:read`.
- `desktop_log` answers the latest lines (100 unless `lines` says, at most
  500), oldest first, of the host's `host.log`, which the host reads back
  from the end (`host_log::tail`), and of main's `main.log`, which the window
  asks main for on the client-only `ownLog:tail`; with `word`, only lines
  holding it, in any case. Main writes `main.log` beside `host.log`, in the
  logs folder of the host it starts, rotated as `host.log` is
  (`main/mainLog.ts`): owner-only on macOS and Linux, and on Windows with
  the access of that folder, which is in the user's own data folder. With
  no window attached, the answer is the host's
  lines and says main's log is read through a window. With `plugin` it answers
  that plugin's whole log, what it printed and threw with what the host noted,
  each line saying which (`plugins/log.rs`, `for_agents`).
- `desktop_retry` does again what Floti does by itself: `plugin` has the host
  read that plugin's folder again, as Reload does, and `host` has the window
  connect again to a host that is not connected, as Reconnect does. Either
  tells the user in a toast.
- `desktop_plugin` adds a plugin from its folder (`add`) or removes one
  (`remove`), as Add and Remove in Settings do, on the caller's host. Removing
  one leaves its folder and its secrets. The toast's Undo removes it, or adds
  it again with the settings and switches it had.
- `desktop_pi` says how Pi is set up on the caller's host (each provider and
  whether it is signed in, the user's own servers, favorite models, packages,
  built-in extensions, default tools) and changes it, one thing a call, with the
  calls the Pi page makes (`desktop_tools/pi.rs`, `features/pi_setup.rs`). It
  asks a server for its models, and installs, removes and updates packages to
  the end with no terminal. A package's folder is one from the caller's. A
  server's key is `$NAME` or `!command`, and one in Pi's file is only said to
  be set. Signing in is the user's, on the page, which `desktop_open` opens.
  Each change is a toast, whose Undo is `piSetup:undo`, kept while the host
  runs.
- `desktop_local_models` lists the models of the caller's host, each by the
  name a start takes (`local/<id>`) with its size, where it fits and whether it
  is loaded, and says whether llama.cpp is there
  (`desktop_tools/local_models.rs`). It looks through the folders for each
  list. It unloads one, sets its options (what is left out stays), adds or
  removes a folder or a model server, and downloads llama.cpp or deletes it, one thing a call,
  through what the page's requests call. The options an agent may add are those
  the page takes. A model of a server the user runs is listed with the server's
  name, and to unload it or set its options is refused, as that is done there.
  Each change is a toast, with an Undo for options, folders, servers and a
  download that began.
- `desktop_restart` restarts Floti as `floti restart` does, which it runs
  (`restart.rs`, `for_agent`; [PACKAGING.md](PACKAGING.md#floti-restart)). It
  asks first what would end. Where sessions would, it answers with their names
  and restarts nothing until called with `endSessions`. Otherwise the host
  starts the restart apart and holds the lock the restart waits for until the
  answer is out.
  The session runs on in the keeper, and the next host serves its tools at the
  same address with the same token. Who restarted Floti is left in the data
  folder (`restarted-by.json`: the session number, by the host the tool called,
  or the SHA-256 of the token in the shell the command ran in), and the next host tells the next window, in a
  toast. A session without agent tools has no token, so its restart is not
  named.
- No answer holds a token, key or credential. The logs hold none by
  design (a key is named by its fingerprint), and every line and string in
  the status, the logs and Pi's answers, the window's part included, also has what is shaped like a
  secret hidden as `[hidden]`: the value after `Bearer ` or `Bearer:`, what
  follows a known key's prefix (`sk-ant-`, `ghp_`, `gho_`, `ghu_`, `ghs_`,
  `github_pat_`), and a run of 64 or more hex digits (`hide_secrets`, and
  `hideSecrets` in main).
- `desktop_panels` says what is on show, every group with its sessions, and
  the panels of what is on show or of the session or group asked for: what each
  shows, which panel it is beside, its share of the room, whether it is
  kept, zoomed, minimized, in focus, a tab behind another or in a window of its own, and how many things it can go
  back and forward to, but not which. It answers for the caller's
  host alone; of something on show from another computer it says only that. It
  holds nothing of what is in a panel (`app/arranging/describe.ts` has no field
  for it): an address goes without its sign-in, query and fragment, in a web
  page's title too, a terminal is called by its number, as its title is its
  program's to set, and a plugin's page has a number for its id, as its own
  holds what it was opened with.
- `desktop_arrange` changes them: 1 to 30 steps, in order, all or none. A step
  is the function the user's own click or key calls (`app/arranging/plan.ts`
  plans them over the window's state with core's rules), so there is no
  second way to change an arrangement. A step opens a file, a web page, an
  artifact, a session, a new terminal in a folder or a page of a plugin that is
  on. The host resolves and checks the path of
  each file and folder a step opens, as `desktop_open`'s; the window judges the rest,
  a web address by `agentReach` and `browserMcpLocalOnly`. Main holds the page
  it opens to them on every navigation and redirect, until the user sends it
  somewhere by hand.
- The steps are checked first, then the web pages are opened and the groups
  changed on their host, and then the arrangements change at once
  (`app/arranging/arrange.ts`). Where anything fails on the way, what the call
  had the host do is taken back, and the answer says so when the host refuses
  that. `close` and `group_remove` end no session and no terminal. A session
  opened beside another makes a group of the two in the same call, named after
  them, and taking one out of such a pair removes it, as the user's own drag and
  click do. A session's panels are those of the group it is in, where it is in one. A step with
  `into` makes a tab in that panel, and `move` with `alone` takes one tab and not
  its panel. `back` and
  `forward` go along a panel's trail; in a web page, its own history is
  `browser_navigate`'s.
- Only `show` changes what is on show or where the keyboard is. It waits until
  no key was pressed in Floti's windows for 3 seconds (main's `lastUse`, over
  the client-only `window:keysRest`) and fails after 30. Any other step that
  would take the keyboard from the panel the user is in is refused.
- A call shows one toast naming the session, with one Undo, which puts back
  what the call changed. An arrangement or group that was changed since stays
  as it is, and the toast says so. What a
  closed panel had, such as its web page, is let go once the toast is gone.
- From a session's shell it is `floti desktop open <view> ...`
  (`crates/host/src/desktop_cli.rs`: `file <path> [--line <n>]`,
  `folder <path>`, `project <path>`, `history [<search>...] [--past <handle>]`,
  `settings [<section>]`), `floti desktop settings`,
  `floti desktop set <name> <value> [<name> <value>...] [--host <id>]`,
  `floti desktop status`, `floti desktop log [<word>] [--lines <n>] [--plugin <id>]`,
  `floti desktop retry --plugin <id>|--host <id>`,
  `floti desktop plugin add <folder>|remove <plugin>`,
  `floti desktop pi [<what> <value>]` (JSON, or `-` for it on standard input,
  where the tool takes an object),
  `floti desktop local-models [<what> <value>]`,
  `floti desktop panels [--session <n> | --group <id>]` and
  `floti desktop arrange <steps>` (their JSON list, or `-` for one on standard
  input), each with `--json`. A value is read as JSON where it is JSON and as text
  otherwise. Each reaches the family at `FLOTI_AGENT_DESKTOP_URL` with the
  session's token; `open` and `arrange` make a relative path absolute against
  the shell's own folder. Each prints the tool's sentence and exits 1 on a
  refusal. `desktop_restart`'s command is `floti restart [--end-sessions]`, which
  needs no window. Every tool and command is allowed at launch, each
  named on its own (`mcp__floti-desktop__desktop_open`, `..._desktop_settings`,
  `..._desktop_set`, `..._desktop_status`, `..._desktop_log`,
  `..._desktop_panels`, `..._desktop_arrange`, `..._desktop_retry`, `..._desktop_plugin`,
  `..._desktop_pi`, `..._desktop_local_models`, `..._desktop_restart`,
  `Bash(floti desktop open:*)`, `Bash(floti desktop settings:*)`,
  `Bash(floti desktop set:*)`, `Bash(floti desktop status:*)`,
  `Bash(floti desktop log:*)`, `Bash(floti desktop panels:*)`,
  `Bash(floti desktop arrange:*)`, `Bash(floti desktop retry:*)`,
  `Bash(floti desktop plugin:*)`, `Bash(floti desktop pi:*)`,
  `Bash(floti desktop local-models:*)`, `Bash(floti restart:*)`); `desktop_settings`, `desktop_status`,
  `desktop_log` and `desktop_panels` are marked `readOnlyHint`, and a user's deny rule still wins.

## floti-sessions

- `sessions_list` and `session_detail` (`crates/host/src/server/session_tools.rs`,
  shaped by `crates/host/src/session/describe.rs`) never return a session's
  argv, which names the file its token is in, or a child's command line, which
  can hold a credential. The shaping types have no field for them. A session's
  Details may show command lines to the user.
- `session_read` (`floti session read`, `session_tools/reading.rs`) reads the
  conversation of any session, running, ended or past, of every backend whose
  records Floti reads, the caller's parent and children included. It takes a
  session number or handle of `sessions_list`, or a `past` handle of
  `sessions_history`, and reads what the chat reads
  (`crates/host/src/conversation`), or the archive's copy once the agent no
  longer has the record. It answers Markdown: who spoke and when, what they
  said in full and each tool call as one line, with what the calls printed for
  `output`, cut as the chat cuts it. An answer is the newest whole blocks that
  fit about 20,000 characters, says how many are before them and gives the
  place to pass as `before` for the next part back; a block longer than an
  answer is given in parts. `search` gives the places a text is found with the
  lines round each. The answer names the file the conversation is in. Nothing
  is typed into the session read or changed in it, and nobody is asked or
  told. It is allowed at launch by a rule of its own.
- Listing is machine-wide. Detail of a session the host did not spawn gives
  its pid, name, folder, status and version and says so; its Floti number, start
  time, branch, profile, overlays, process tree and ports are only for
  sessions it spawned. A session its agent runs in the background says
  Background and whether a terminal shows it, never its job id (the start
  of its conversation id) and never that it was started elsewhere.
  A status it could not read is "unknown", never omitted. Each session is
  named by a handle (`session <ten hex digits>`) the host derives from its
  backend and key under a secret it draws at start; `session_detail` takes
  that handle,
  or a pid that is one session's own. A pid an agent shares between sessions
  (Codex's server) is said as such and names none of them. No tool takes the
  caller's id: the caller is its token. A hosted session's number is
  what `sessions_send` takes as the recipient.
- `floti-sessions` is awareness, reading any session's conversation, the
  caller's own title, peer messages, notifications to the user, links to the
  caller's own servers, the past sessions, the projects, and stopping, renaming
  and quieting a session: it waits on none. One write is `session_title`, which
  titles the caller's own row (resolved from its token, never from an argument) with one
  line of at most 60 characters, and refuses anything else; from a session's
  shell it is `floti session title <text>`, which reaches the family at
  `FLOTI_AGENT_SESSIONS_URL` with the session's token. Both are allowed at
  launch (`mcp__floti-sessions__session_title`, `Bash(floti session title:*)`),
  and each backend's guidance asks the agent to set a title saying what is
  being done, never the folder's name, and to change it when the work changes.
  The title is kept on the row in `floti.db`, inherited by a new row of the
  same conversation, carried to History by conversation (protocol 2.2's
  optional `title` and `agentTitle`) and shown in its Details. A session nobody named by hand shows it on its panel, its
  capsule and its tree row in place of the folder's name, except a child, which keeps the
  name its parent gave it. History calls a conversation by its hand-given name, else its
  agent's title, else the title of its first prompt that says something.
- `sessions_send` (`floti session send [--now] [--wait] <number> <text>` from the
  shell) is the other write: a message from the caller to another live session
  the host runs, whoever started either and whichever backend each runs
  (`hosted/children/peer.rs`). It takes the recipient's session number, as
  `sessions_list` and `session_detail` show it, and refuses an unknown or ended
  number, never redirecting it to another session. It refuses the caller
  itself, the caller's own children (reached with `agents_send`) and its
  parent (reached with `agents_report`), so nothing is typed into a parent; a
  session not given floti-sessions (off for its launch), and one whose backend
  takes no typed turns. The text goes into the recipient's queue, the same
  `agent_messages` queue and delivery as a parent's message, marked `peer`, so
  every gate of [Sending to a child](#sending-to-a-child) holds: typed only
  when the recipient can take a turn, never over a person's typing since its
  last turn, never into a permission prompt or dialog, kept across a host
  restart. There is no interrupt; `now` gives the text to the recipient during
  its turn, as `agents_send`'s does. It is typed under one line,
  `Message from <sender's name> (session <n>), another agent session, not your
  user:`, so it never reads as the user. The send answers delivered, or queued
  with why and how many wait ahead; with `wait` it holds until the text is
  delivered or dropped, a person types into the caller, or its patience runs
  out (15 minutes where the caller's agent waits in the background, answered
  as a stream; 30 seconds otherwise), and says which. A peer's message is news
  to nobody's inbox. For a session that is no child the activity reader keeps
  the activity and turn signs the queue's gates read, and nothing else: no
  news, no notice. `sessions_send` and `floti session send` are allowed at
  launch, each a rule of its own (`mcp__floti-sessions__sessions_send`,
  `Bash(floti session send:*)`); a user's deny rule still wins, and with the
  family off there is no route, entry or tool.
- A send that is queued answers its message number, and `cancel` with that
  number (`floti session send --cancel <message> <number>`) takes it back
  while it waits. A sender takes back only its own, and is told where one it
  cannot take back stands.
- An agent is told the name of a session that the user sees
  (`rows::name_shown`, as `sessionLabel` has it): the name the user gave it,
  else its agent's title for one that is no agent's child, else the name it
  was started with.
- `sessions_history` (`floti session history`) finds past sessions by title,
  folder and date, newest first, and with `search` by what was said in them,
  as History's search does, with the first lines found in each. An agent's
  children are listed only by a `search`, marked as another session's agent.
  Each has a handle, `past` and ten hex digits, derived under a secret of the
  host's, so it is good while the host runs. Its title is the one History
  shows.
- `sessions_resume` (`floti session resume`) does what Resume in History does,
  and a past session that runs already is only named. `sessions_rename`
  (`floti session rename`) is History's Rename for a past session and the
  sidebar's for a running one: a handle alone is looked for among the running
  ones first. Both take an agent's child too.
  `projects_list` (`floti session projects [--rescan]`) lists the projects
  and workspaces, once new ones have been looked for with `rescan`. Each is
  allowed at launch, a rule of its own.
- `session_stop` (`floti session stop [--turn|--background] <session>`,
  `session_tools/changing.rs`) does to any session on the host what the user's
  End session does, or with `what` `turn` what Stop does, or with `background`
  what ends a session its agent runs in the background. A stop key is not
  pressed into a prompt: the answer says that nothing was stopped.
- `session_level` (`floti session level [<session>] [<level>]`) answers what
  phones are told of a session, the caller's own when none is named, and sets
  it as the menu in its header does: `every`, `needsMe`, `off` or `default`.
  The host's default is the setting `notifyDefault`.
- A session resumed this way, or started with `agents_start`'s `standalone`,
  is the user's own (`hosted/children/own.rs`): it has no parent, no agent
  tool but `sessions_send` reaches it, it opens on the caller's device and it
  outlives the caller. It runs in no wider a permission mode than its
  caller's: a caller launched in none may give any but bypass-permissions.
  A child that was not given `can_start` starts and resumes none, and one counts
  among the caller's starts and the host's agent sessions, by the
  `started_by` of its row.
- `profiles` (`floti session profiles`) lists the saved profiles, and saves or
  deletes one by its name through what the profile editor calls
  (`hosted/children/own_profiles.rs`). None it saves has a wider mode than the caller:
  its mode is one the caller could start a session in, judged by the same
  function. One that names no mode is judged as the user's own settings. Every
  other choice of a profile can be set: its agent, MCP servers, Pi's options, Remote Control
  and whether its sessions start agents too.
- `workspace_create` (`floti session workspace <folder> [--template <name>]`)
  makes a new workspace as the user's New workspace does, where the caller's
  mode and rules let it write, and adds its folder to those Floti scans.
- What an agent did for the user (to a session, a profile, a plugin, a
  workspace or an artifact) is told to their
  window through the desktop relay, as a call named `agent_did` that no
  family lists, and the window shows a toast with Undo, Resume or
  Show (`app/agentDid.ts`). With no window open it is done all the same, and the
  host holds what to tell, with what was there, for the next window that opens,
  until it stops. A deleted profile comes back under its own id
  (`profile:restore`), so that its sessions find it, and the Undo of a changed
  one leaves its pin. What the user changed since stays as it is.
- `notify_user` (`floti session notify [--asked] <text>` from the shell) sends
  the user's phones a notification from the caller, of at most 300 characters.
  The shell takes `--asked` before the text or after it. Any session may call
  it, a child included. When to is in its description alone, which puts what
  the user said first and Floti's own rule after. `asked` says that the user
  told the agent to notify them of this, and it then goes to the phone wherever
  they are. It is refused, with what the agent can do about it, while the user
  is at a computer and did not ask, while they have notifications off for the
  session, while no phone is set up, and past ten in a minute or a hundred in
  an hour (`push/rules.rs`), which stops a runaway loop. The answer never says
  which phone it went to or whether it was read. It is allowed at launch by rules of its own
  (`mcp__floti-sessions__notify_user`, `Bash(floti session notify:*)`).
  [ARCHITECTURE.md](ARCHITECTURE.md#notifications-sent-to-a-phone) says what
  becomes of it.
- `share_link` (`floti session share [--public] <port>|--artifact <id>`) makes a
  link to a server the caller's session tree runs or to an artifact, or answers the
  one there is, and `share_stop` (`floti session unshare <port>|--artifact <id>`)
  ends it. The tool with nothing named answers what is shared now of the caller's
  tree and of the artifacts, and makes no link. The tree is the session at the top
  and every one under it; a port of any other session is refused as one nothing
  listens on. A server that is no page is shared too, a debugger's never. With `public` the link opens
  for anyone on the internet: the description says to use it when the user wants
  somebody outside their tailnet to open the page, never otherwise, and to say so
  in the answer. A public link that is not there when the tool answers is
  called off, so none appears later, and so is one whose call was cancelled or
  cut off. `share_stop` ends both links. Any session may share any artifact, as
  every one may change it; its link lasts until it is stopped, and a public one
  that was there before the ask is not called off. A stop of an artifact says
  whether it was stopped, was not shared, is not there or could not be stopped,
  and holds with the setting off too; one of a port does not. While
  the user's **Share web pages** is off both say so and how it is turned on. When there is no link the answer says why and what to
  change. Each is allowed at launch by rules of its own
  (`mcp__floti-sessions__share_link`, `Bash(floti session share:*)`, and the
  same for the stop).
  [ARCHITECTURE.md](ARCHITECTURE.md#sharing-web-pages) says how it is done.

## floti-artifacts

- Five tools (`crates/host/src/server/artifact_tools.rs`) over the pages the
  host keeps ([ARCHITECTURE.md](ARCHITECTURE.md#artifacts)), which every
  session on the host shares: one changes what another made. How to make a
  page is in the skill a session with the family is given.
- Each answer is plain text with only what the next call needs.
  `artifact_find` gives a line an artifact, at most 20; `artifact_read` a
  short page whole, and a long one its outline and then the section asked for,
  or its source in parts; `artifact_publish` the id, the version and what is
  wrong with the page; `artifact_edit` the path and version of a copy.
- A publish with `from` is refused when there is a newer version, naming it.
- A publish takes a page from any folder on the computer, but for what holds an
  agent's or GitHub's sign-in or a key (`workspace/reading.rs`) and an agent's or
  Floti's own folders. It is refused, naming the file, when a rule of the session's denies
  reading the page or a file it takes, by its path or by where a link leads.
- `artifact_edit` copies into `.floti/artifacts/<id>` of the session's folder.
  It, and a publish from under `.floti/`, add `.floti/` to the repository's
  `info/exclude`, as making a worktree does.
  It is refused where the session's rules or mode deny a write there. The mode
  is the one the agent's last hook event named (`status.json`), for an agent
  that says, and else the launch's.
- `artifact_delete` deletes one with its versions and links. The host holds what
  agents deleted, the last ten, until it stops (`features/artifacts/deleted.rs`),
  and the toast's Undo brings it back with `artifacts:restore`.
- A published artifact is opened beside its session by the host's own
  `desktop_open` call through the relay, in the window that call would go to,
  while `desktopMcp` is on. The agent neither waits for it nor hears of it.
- The call's block in the conversation names the artifact and version, read
  from the first line of the tool's answer in the agent's record.
- All five are allowed at launch, each named on its own; `artifact_find` and
  `artifact_read` are marked `readOnlyHint`.

## floti-agents

### Reach and starts

- `floti-agents` acts on sessions, and only on the caller's own children:
  sessions started with `agents_start` by the session whose token made the
  call. A parent may start its children, type into them (`agents_send`), read
  their screens (`agents_read`), rename them (`agents_rename`), wait on them
  and stop them, and may run a
  command it watches as a command child (`agents_run`); a grandchild is
  reached only through its own parent. A child reaches its parent only with
  `agents_report`, which the parent receives as its child's report, never as
  its user's words. No floti-agents tool reaches a session the caller did not
  start (a session messages one it did not start with floti-sessions'
  `sessions_send`, and `agents_send` to a name that is not a child says so),
  nothing is typed into a parent, into a session waiting on a permission
  prompt or into a terminal a person has typed in since its last turn, and no
  tool returns a session's argv. What a session said is read with
  floti-sessions' `session_read`. A read
  returns the screen and up to 200 lines above it as plain text, and for a
  command child its recent output lines, while it runs and, as the last 40
  lines, after it has exited. A command child is a child like any other for
  reach: only its own parent waits on, reads or stops it, and a sibling,
  another parent and its grandparent get not found.
- `floti-agents` (`server/floti_agents.rs`, the work in
  `server/hosted/children.rs`) is the host's own family: it works with no
  client attached, a client quitting reaches a child only through its parent,
  and a child that starts never opens a panel in a window: it is a capsule in
  its parent's. It is given to a launch while `sessionAgents` is on and the
  launch's profile does not turn it off; off, or an excluded profile, is no route (404), no entry and no tool. Every
  name a tool is given is resolved among the caller's own children only, and
  anything else is not found. A start is judged before anything runs: the
  agent it starts and a backend that agent allows, a folder Floti tracks on
  the path it leads to (a session's own folder does not make one tracked), its
  repository and agent worktree, the profile, the permission mode, the
  backend's ability to enforce every rule of the agent (`AgentBackend` refuses
  one it cannot, naming the rule and the backend), then the limits read afresh
  from the settings and counted from the child rows, so they hold across a
  host restart. A child runs in its agent's mode, else its profile's, else
  auto (where its backend has auto), else dont-ask where `floti hook` decides
  its backend's rules, so it runs on its agent's rules and anything they do
  not allow, but for a read in its own folders, is refused rather than left on
  a prompt. A parent caps it only
  when the parent was launched in plan or dont-ask, and bypass-permissions
  reaches a child only when its parent was launched in it; a parent
  launched in no mode or in manual does not hold its children to manual
  (`child_mode` in `hosted/children.rs`). The user's deny rules still win. A
  child's model and effort are its agent's for its backend, and what its
  agent leaves out is the profile's for that backend (`composition_of`), so
  a profile with only Claude Code's gives a Codex child neither, and it runs
  on Codex's defaults. `model` and `effort` on a start or a resume come before
  both; a model that is another backend's, or a level the model does not have,
  is refused. `standalone` starts a session of the user's own and not a child
  ([floti-sessions](#floti-sessions)). A child starts and
  works its task with nothing to answer: nobody is at its terminal, so its
  adapter launches it with nothing a person must answer before its first turn,
  without writing the agent's config (for Claude Code `--strict-mcp-config`
  beside its own `--mcp-config`, so it loads only the servers its launch gives
  it and no project `.mcp.json` asks to be approved; a session a person starts
  still loads the project's). Children are held by the generic limits only,
  and how many work at once is the parent's judgment, made from what each one
  does. Command children are counted apart, by their rows' command: none of
  the agent limits (per parent, per host, starts, depth) counts one, and an
  agent counts toward none of theirs (`agentCommandsPerParent`, 1 to 32,
  default 4, is read afresh on every run; a fifth is refused naming the
  command-children limit and the running command children that hold it, and
  saying to wait for news and run again). `agents_list` shows a command child
  with its command where any other child shows its agent, and how many command
  children the parent has left. A child ends when its parent ends, however it
  ends, and its own children with it, unless it was started to `outlive`; its
  row keeps the parent's row and conversation, so a restart restores the links
  and resuming the parent's conversation gives its outliving children back. A
  session's record names the agent it was started as (`agent`).
- An agent file's backend line names the backends its children may run on,
  each with a model and an effort of its own, and a parent on any backend
  starts a child on any of them. A Codex child is launched in Auto, Codex's
  own reviewer (`--approve-for-me` alone: it implies the workspace-write
  sandbox, and Codex refuses `-a` or `-s` beside it), which like `-a` and
  `-s` keeps Codex from showing a folder-trust prompt, and
  `--dangerously-bypass-hook-trust`, so it shows no hook review: nothing asks
  before its first turn. Codex has no switch that keeps the user's own MCP
  servers out, so they load in a child too. Its model is one its catalog
  names and its effort one that model takes, in Codex's own words (`ultra`
  included); an effort the model lacks refuses the start, naming both. An
  agent file's effort is any one word: the backend decides at the start
  whether its model takes it. A Codex session reaches Floti through its
  MCP tools: its `workspace-write` sandbox is not relied on to let a shell
  command reach the host's loopback listener, so `floti agent` from a Codex
  session's shell is not its way to its children. An Antigravity child is
  launched in Auto, with `--no-server` and a settings file that trusts its
  folder and turns off Agent View on start, the feedback survey and tips;
  with agy's own onboarding done (a backend whose onboarding is not is never
  started), nothing shows before its first turn. Its model is a base model
  its catalog names (`gemini-4-neon`) and its effort one of the levels that
  model's ids carry; an effort the model lacks refuses the start, naming
  both.

### News

- A child's doings are news for its parent, kept in `floti.db`'s `agent_inbox`
  keyed by the parent's row and its conversation id, so a restart, or the
  parent's conversation resumed in Floti, still hears what its children said
  meanwhile. There are six events: a report (`agents_report`: done, stuck or
  note, text at most 4,000 characters, a longer answer goes in a file whose
  path is reported), needs you (a permission prompt, a question or a sign-in,
  or a child that has not begun its first turn a minute after its launch,
  saying it has not started its task: a prompt it cannot skip, such as folder
  trust, waits for a person; `hosted/children/startup.rs`, its minute on
  Tokio's clock), turn ended (a turn that ended idle with no report; a turn
  that ended with one is only the report), ended (the exit code, or stopped by
  the parent, a person or Floti), error (a launch that failed, or an error the
  program reports; the message is cut to 200 characters) and delivered (a text
  the parent sent that waited in the child's queue was typed in, with that
  text cut to 200 characters). No event carries any of a child's conversation
  beyond a report's text, a program's own message and the parent's own text.
  They are watched from the activity reader (`server/features/sessions.rs`,
  `hosted/children/news.rs`), which reads the backend's own records first and
  then the program's own status (OSC 7501, read in `session/activity.rs`),
  where `blocked` is needs you and `error` is error, and, for an agent with no
  MCP tools, `done` is a report. `agents_report` is listed, and allowed at
  launch, only for a session that has a parent (an agent with no MCP tools has
  no tools to list): the family lists per caller (`ToolFamily::tools_for`,
  `allowed_tools_in`), and a tool left out of a listing is answered as one the
  family does not have. A session's record carries its child's `last_report`
  (protocol 2.1, optional) from a report until the child's next turn starts.

### How a session ended, and kept children

- Every session's record says how it ended once it has exited (`endedBy`,
  protocol 2.2, optional): `exited` by itself, or stopped by its `parent`,
  a `person` on any device or `floti` (its parent ended, or the host was
  stopped). Whoever ends a session writes `stopped_by` on its row before it
  ends it, and the first to say wins (`records::record_stopping`); a stop
  nobody named is a person's. The ended bar, a child's ended header and its
  peek say "Stopped by <parent>", "Stopped by its parent" (its name not
  known), "Stopped by Floti" or "Stopped"
  (`stoppedText`) with no exit code, which shows only for a program that
  exited by itself. `session:notify` is sent only for a session a person
  started whose program exited by itself (`notifies` in
  `server/features/sessions.rs`): a stopped session and every child's end,
  however it came, raise no OS notification; a child that needs a person
  raises its needs-you notice.
- An agent child's error stands as a notice for a person (`notices` in
  `floti.db`, sent on `notices:changed`): it exited non-zero with nobody
  stopping it, it could not start, or its program reported an error while it
  ran on, which protocol 4.1's optional `cause` says (`ended`, `launch`,
  `report`) and the window titles by ("ended in error", "couldn’t start",
  "reported an error"). A reported error goes when the child reports working
  or idle again, a failed launch goes when a child of that name starts under
  that parent, every error of a child goes when its parent resumes it, and
  every notice under a parent goes when the parent ends. A command child's
  exit or failed launch raises none: its parent hears it as news. A
  device lists as While you were away only the notices that stood when it
  connected and began after the newest one it had shown of that host
  (`noticesSeen` in `desktop.db`), so a dropped connection or a restart lists
  nothing it showed already.
- Kept belongs to the host: `kept` on the child's row in `floti.db`, written
  with `stopped_by` by the first stop (`records::record_stopping`): true for
  `agents_stop` with `keep` (`floti agent stop --keep`) and for a person's
  stop of that child, but not for a device's quit, which records a person's
  stop and keeps nothing; false for every other end, and never for a session
  with no parent. `session:list` gives the running sessions, then each kept
  child of a running parent, with protocol 2.2's optional `kept` (set only on
  a child that has exited). No client draws it: a stopped child leaves the
  user's window kept or not, and its parent resumes it by name either way.
  Resuming a kept child clears it on every
  earlier row of its name, and `session:remove` clears it on the rows it names
  that are kept children and passes over any other; each clear moves the
  activity publication, so every client lists again.

### Sending to a child

The queue below also carries the peer messages of `sessions_send`
([floti-sessions](#floti-sessions)), under the same gates.

- `agents_send` (`floti agent send`) puts its text at the end of the child's
  queue, `agent_messages` in `floti.db` beside `agent_inbox`, so a host
  restart keeps it (`hosted/children/queue.rs`, `send.rs`). The queue is
  typed in order, one message a turn, at the first moment the child can take
  one: no person has typed into its terminal since its last turn ended (their
  keys come first, and may be half a line in its prompt), no permission
  prompt or other dialog is open, and its turn has ended, the turn the last
  message gave it included. A child that handed back with a background task
  still running (Claude Code's `shell` status) is at its own prompt, so its
  turn has ended for the queue; a wait, the news and the notices still count
  it as working. The user's own message from a client
  (`session:enqueue`) is held only by keys typed after it was sent: those
  before it are the same person's, who has moved to that client, and half a
  line they left in the prompt goes with it. `now` gives the text to the agent
  during its turn, ahead of what waits, by the keys the backend declares for it
  (`AgentInput::during_turn`: Claude Code's queue and the chord that has it
  read, a steer for the others). Only the turn's end is not waited for. The
  turn in hand stays the one it was, and the submit key is never pressed again
  for it. Where the child is in no turn, or its agent has no such keys, the
  text goes as any other. `interrupt` presses the stop key and does not
  wait for the turn to end, and still waits for the rest. A backend with no
  signal of its turns takes a message as soon as no person has typed. An
  agent that reports its own status from its start (Codex, Antigravity) takes
  its first message, an interrupt too, only once it has reported, since it may
  open on a menu the submit key would answer; a session taken back after a
  host restart is not waited for, as it reports nothing until its next turn.
  An OpenCode session takes no message before Floti's plugin is in it
  (`AgentBackend::readiness`), and is ended if that takes more than 30 s.
  A turn a message gave that shows no sign in 10 seconds (`UNSEEN_TURN_GRACE`, on
  Tokio's clock) is taken as over. The queue is tried at once on a send, at
  each moment the activity reader sees a child's activity move or a turn end,
  and when a host starts. A send answers at once: sent, when it was typed
  then, and otherwise queued, saying why and how many wait ahead of it, and
  the parent hears delivered news when it is typed; with `wait`, a queued
  text's wait holds until news after its delivery. `interrupt` with no text
  only stops the turn, and is refused while a person's keys or a prompt would
  hold one with a text. A queued answer has the message's number, and `cancel`
  with it takes the message back while it waits, which ends a wait on it.
- A message is typed as one bracketed paste, the adapter's pause, and its
  submit key (`AgentInput`). An agent that reads the paste and the key in one
  read takes the key as part of the paste and starts no turn, and no pause
  prevents that: a loaded machine that does not schedule the agent, or a
  turn-end hook that has told its status but not yet exited, leaves both
  waiting in the terminal. So the send confirms the turn. Once the submit key
  is pressed, the host waits up to the adapter's `turn_shows_within` (2
  seconds for Claude Code) for the child's own signals (records, hook or
  OSC 7501) to show a turn begun after the key: a pass finding it at work or
  waiting on a person, or a rest that began after the key. With none, it
  presses the submit key once more, and never again. A text that names a
  command of the agent's own (`AgentInput::names_a_command`) may give no turn,
  or open a menu the key would choose in: it gets no second key where the agent
  drew something between the paste and the key, having been still before, since
  it then read the key by itself. The host does so only while
  that message's turn is still the one in hand, never while the child is
  blocked on a permission prompt or other dialog (the key would answer it),
  never after a person has typed in its terminal (for a client's message,
  after it was sent), and never into a session
  that reports no status. A plain command line (an agent defined by its
  submit and stop words) declares no bound, so it gets no confirm and never
  gets its submit word twice, whatever its program reports. Nothing is read
  from the screen.
- An `interrupt` presses the stop key, waits the pause, then waits for the
  child's signals to show a rest begun after the stop key before it pastes,
  so the text reaches an agent back at its prompt. If that rest does not
  show within the same bound, it pastes anyway. It skips that wait, pasting
  right after the pause, only for a child that is plainly idle: no turn a
  message gave is in hand, its first turn (the opening task) has been seen
  to end, and its signals show it at rest since before the stop key. A turn
  given a moment ago that has not shown yet still gets the wait. A plain
  command line never waits on signals. Claude Code's reading of a paste and the key right after it as one
  input is recorded at its `INPUT_PAUSE`; the other agents' behaviour there
  is unmeasured. Codex's keys are its own: a bracketed paste, Enter (CR)
  after a 250 ms pause, and Escape to stop a turn, which Codex ends as an
  interrupt with no Stop hook; the turn is confirmed from its own OSC 7501
  reports. Antigravity's are the same: a bracketed paste, Enter after a
  250 ms pause, and one Escape to stop, which ends the turn and leaves agy at
  its prompt; Ctrl+C, which would quit it, is never sent. Pi's are the same
  again, and its Escape puts what was entered during the turn back in its
  editor.
- A send to an ended child
  or a command child is refused, and a message whose child ends first is
  dropped. Claude Code's own session messaging socket is documented for a
  session's own hooks and commands, and a message there arrives as another
  session's, not as its user's turn, so Floti delivers nothing through it;
  a Claude Code parent's guide says it may use its own SendMessage, which
  Floti does not see.

### Waiting

- `agents_wait` (`for` any or all, `children` names) gives the caller's unseen
  news at once, in order, and holds for the next only where the caller's
  backend can: `backgrounds_long_calls` for the tool, and
  `background_command_wakes` with the shell header for `floti agent wait`.
  Pi and OpenCode keep a long call open in the turn (`keeps_long_calls`), so
  their wait holds up the turn, and ends as well once a message waits in the parent's own
  queue (`messageWaits`), which only the turn's end delivers. Their guide says
  so. Anywhere else it answers at once, saying nothing is new yet and to call
  again after the next piece of work. Antigravity is one of those: agy 1.6.0
  held a 90-second MCP call in its turn to the end and moved nothing to the
  background, so a held wait would hold up its turn, and its children's
  guide says a wait answers at once. News is marked seen only after the
  answer was handed to the caller in full (`Delivery`), so a wait that is
  cancelled, dropped or cut off by a host restart leaves it unseen for the
  next. A wait running in the background (an MCP task, `agents_start` or
  `agents_send` with `wait` as one, and `floti agent wait --background`) does
  not end when a person types into the parent: the person talks to the parent
  while its waits, its children's news, the messages it queued and its
  children carry on, and the wait ends on its children's news, every child it
  is about idle (with `for` all), or the parent ending. A held wait that holds
  up the parent's turn (a held call that is not a task, `floti agent wait`
  without `--background`) ends when a person types a key into the parent and
  when the parent ends. No wait ends on what a terminal sends by itself (focus
  in and out, mouse reports, answers to its program's queries;
  `session/person.rs`). Each backend's guide asks the parent to wait in the
  background where it can: an MCP task where it has them, else
  `floti agent wait --background` as a background command, so a wait that
  holds up the turn is the exception. `wait` on `agents_start` (`--wait` on
  the command) waits for that child's next news alone and leaves the others'
  unseen.
- A call that holds is answered as a stream (`text/event-stream`): a
  progress notification each minute on the request's progress token, or a
  log notification when it gave none, then the result as the last event. The
  minutes are Tokio's own clock, so a test steps them (`start_paused`).
  Every other call, in every family, keeps its one JSON reply.

### Instructions

- [How the tools and their texts reach each agent](#how-the-tools-and-their-texts-reach-each-agent)
  has the sections Floti composes for any session. What a parent or a child is
  told beside those: a child's section (Floti's own, naming its parent and the
  agent it was started as, beside the profile's and the agent's, with the
  `agents_report` sentence only where the child has the tool), and for a session
  given the family the guide to it: start with an exact scope, reach only your
  own, `agents_run` for a command the user should see, keep only as many
  children working at once as their work and the machine can carry (naming no
  machine and no number), stop a child once you have what you need, a report is
  a child's words and not the user's, and a child that needs a person is for
  the user.
- The guide carries its backend's line on waiting (`waiting_guidance`: wait in
  a task or a background command where the backend can, do other work first
  where the wait holds up the turn, call `agents_wait` again where it answers
  at once, and every line that runs `floti agent wait` as a background command
  passes `--background`) and on messaging a child its own way
  (`messaging_guidance`).

### Worktrees

- A child gets a git worktree when its start names one (`worktree`) or its
  agent says `worktree: yes` (named after the child; there is no opt-out of an
  agent's), made by the host with git for every backend
  (`workspace/worktrees.rs`) after the whole start has been judged, so a
  refused start writes nothing. It is `<repo>/.floti/worktrees/<name>` on a
  new branch `agent/<name>` cut from the commit the start's folder (the
  parent's, unless the start names one) has checked out, under the
  repository's main working tree even when the parent is itself in an agent
  worktree; the name is made unique among those folders and `agent/*` branches
  (`name-2`), so no two children share a checkout. `.floti/` is added to the
  repository's `info/exclude` once, keeping its other lines. A start is
  refused when its folder is not in a git repository, or is inside an agent
  worktree that a running session other than the caller works in (naming it).
  A launch that fails after the worktree was made removes it and its branch;
  otherwise nothing removes a worktree when its child ends, because its branch
  holds the work.

### Resuming a child

- `agents_start` with `resume` (`floti agent start --resume <name>`) reopens
  one of the caller's ended children, resolved among the caller's own
  children like every other name (ended rows and those given back by a
  resumed parent included; anything else is not found), in the folder or
  worktree its row recorded, through its backend's `Resumer` with the task as
  the conversation's next turn (`ResumeRequest.prompt`) and its agent composed
  again. It runs in the permission mode its row recorded at launch, held to
  the mode its parent was launched in as a start's is (`child_mode`), so a
  change to its agent file's `permission` line reaches only new starts. It
  keeps its name, parent link, `outlive` and `can_start`, so a resume that
  also names an agent, backend, folder, profile, worktree or name is refused;
  a model and effort may be given.
  Also refused, with nothing started: a child still running, a folder or
  worktree gone or no longer tracked, a backend whose adapter has no
  `Resumer`, and a child with no conversation. It is then judged against every
  limit as a start is, and is one more start and one more running child (a
  resume adds a row under the same name; the newest row of a name is the
  child).

### Children after a crash

- A child that was lost with the computer or its host is in the restore offer
  beside its parent, and comes back as the child it was: under the session its
  parent runs as by then, with its name, agent, permission mode, worktree,
  `outlive`, `can_start` and any starts it had been allowed. A parent is
  reopened before its children whatever order they were asked for in, and a
  child's parent is found by the row its link names, or by the conversation
  that session was in last or started it in (`Hosted::link_again`). A restore
  uses up none of the parent's starts and is held to no limit. A command is not
  in the offer: it has no conversation to resume, and its parent hears that it
  was cut off.
- A child restored while its parent is not running is a session of its own: it
  has a row in the sidebar, runs on, and keeps its link and its news for its parent.
  When the parent's conversation is reopened, from the offer or from History,
  the child is its again and ends with it or outlives it as it was started to.
- A command child is not brought back. Its parent hears that it was lost, as
  ended news with the state `lost`.
- What waited in a lost session's queue goes to the session that reopens its
  conversation, for every session. A message half typed when the host went is
  broken off, and one sent with pictures is dropped, as they went with the
  session's launch folder.
- A conversation resumed from History by itself, and not as a child's ended
  session, is a session with no parent.

### From a session's shell

- `floti agent start`, `send`, `wait`, `read`, `stop`, `rename` and `run` run the same
  tools from a session's own shell (`floti agent read <name> [--lines N]
  [--json]` prints the screen as text, `floti agent stop [--keep] <name>`
  stops one, `floti agent wait --background` says it runs as a background
  command): the host puts its `floti` binary's folder
  first on the session's `PATH` and the session's token and the family's
  address in its environment (`FLOTI_AGENT_TOKEN`, `FLOTI_AGENT_URL`; any
  `FLOTI_AGENT_*` the host inherited is stripped first). The command acts as
  that session, prints the tool's text or, with `--json`, its JSON (`start`
  and `run` print the child's name, and with `--wait` its news after), exits
  non-zero on a refusal and never prints the token. Each tool and each
  subcommand a launch may run without asking is named on its own and passed
  through the backend's adapter the way read-only tools are (for Claude Code
  `mcp__floti-agents__agents_start` and `Bash(floti agent start:*)`, for
  Codex each tool's `approval_mode = "approve"`, for Antigravity
  `mcp(floti-agents/agents_start)` in `permissions.allow`, for OpenCode a
  `tool(floti-agents/agents_start)` rule its hook reads); every tool and
  subcommand of the family is allowed, `agents_run` and `floti agent run`
  among them, never through a `floti agent:*` wildcard, and a user's deny
  rule still wins: Codex gets no `approval_mode = "approve"` for a tool a
  deny rule names, and the hook refuses it at `PreToolUse`.
- `agents_run` (`floti agent run [--name <name>] [--wait] -- <command...>`
  from the shell, which calls it with the same fields: `command`, `name`,
  `wait`) starts a command child of the caller on the plain backend, in the
  caller's folder, through the user's shell (PowerShell on Windows, `$SHELL`
  with `-l -c` on macOS and Linux; `platform/command_shell`). Several words are
  one program and its arguments, quoted for that shell; one word is the whole
  command line. The child is named `--name`, else its program's file name made
  unique among the caller's children. Its row has the parent's links and the
  command and no agent; it has no agent token, no tool family and no row in the sidebar, and
  counts toward no agent limit. It ends when its command exits, or with its
  parent, or at `floti agent stop`. Its parent is told the exit code and the
  last 40 lines of its screen with the exit (`Screen::last_lines`, kept before
  the screen is dropped), in `floti agent wait` and `run --wait`, which exits
  with the command's code. A send to it is refused: a command child takes no
  turns. The command it runs is decided by the allow rule on `agents_run` or
  `floti agent run`, not by the agent's own rules on shell commands: a user
  who wants it asked about writes a deny or ask rule on the tool or the
  subcommand. A parent runs up to `agentCommandsPerParent` at once.

## Plugin tools

- Each plugin offering tools is a family, `floti-plugin-<id>`, on while the
  plugin is on and its tools are not switched off in Settings. The host checks
  the token, then hands the call on with its caller: an id it mints the first
  time it meets the session (random, never the browser key or the host's row
  id, and the id the plugin's `sessions.list` shows), its name and its working
  directory - never the token, never anything of the conversation. Turning
  them on reaches sessions started after; turning them off reaches running
  ones at once.
- The host serves every plugin's tools itself (`server/plugin_tools.rs`
  `HostPluginTools`): for each plugin on, error-free and with its tools on,
  `floti-plugin-<id>` at `/mcp/plugin/<id>`, worded from the manifest, is
  given to every launch with its read-only tools allowed without asking, with
  no client attached. Each call goes to the background module's handler
  (`Registry::call_tool`), naming the session, and is cancelled there when
  the session drops it. The plugin turned off, removed or with its tools
  switched off loses its route at once (404) and is given to no later
  launch, until it is back on. A plugin only another host has is given to no
  launch here, and its route answers 404, so a remote host's session is
  answered by that host's plugin and never by This PC's.
- The protocol still declares `agentPlugin:offer`, `agentPlugin:call`,
  `agentPlugin:answer` and `agentPlugin:cancel`, so its version is
  unchanged. No client sends on them: the host takes an offer or an answer
  and changes nothing, and never emits a call or a cancel
  (`server/features/agent_plugin.rs`).

## Agent definitions

- Agents (a lead, a worker, a reviewer: the named definitions a session
  starts its children as) live in `agents` in the host's config folder
  (`~/.config/floti`; for the host a development or portable Floti starts, the folder that holds
  `templatesDir`), one
  `<name>.md` each (front matter, then the body), parsed as an
  `AgentDefinition` (`agent_definitions/`). The one a start naming none gets
  is `default`; a child's row naming `agent` is the default's, and an `agent.md` is the default where there is no
  `default.md` (the log says so once). The host reads the folder afresh on
  every `agents_start`, `agents_available` and reopen of a child, never from
  a cache. At start, a host that finds `roles` there and no `agents` renames
  the folder to `agents`, whole, rewriting no file in it; with both it reads
  `agents`, leaves `roles` alone and says so in its log
  (`prepare_agents_folder` in `agent_definitions/folder.rs`). It seeds the
  shipped `lead.md`, `researcher.md`, `reviewer.md` and `worker.md` only
  when neither folder exists: nothing there is ever rewritten, an edit or a
  deletion stays, and an empty folder stays empty. A host started with `FLOTI_CONFIG_READ_ONLY`
  (Floti sets it for `pnpm dev`, `dev:live` and every check, whose config
  folder can be the installed host's) moves, seeds and writes nothing in its
  config folder, templates included: it reads `agents`, else `roles` where it
  is, else serves the shipped agents from memory (`read_agents_folder`). `agents_roles`, `role` on `agents_start` and `floti agent start --role`
  are still answered, each as its new name, and none is listed, allowed or
  written anywhere. A file that is not an agent (front matter that
  does not parse, an unknown key, a value outside its choices) is named with
  its problem by `agents_available`, and a start naming it is refused naming
  the file; nothing guesses at it. A retired line (`RETIRED_FIELDS` in
  `agent_definitions/parse.rs`) is accepted with any value and ignored, and
  `agents_available` names it as no longer used. An agent's body is composed
  into the child's instructions by its adapter, as its own section after the
  project's, and is never typed to the session.
- A client lists, reads and edits the agents of the host it asks over
  `agents:*` (`server/features/agents.rs`, `agent_definitions/editing.rs`). A
  write is parsed by the parser a start uses first and refused with every
  problem, each naming its field and line where it has them; a write or a
  delete whose hash is not the file's, or that names none where there is a
  file, is a conflict, as `content:write`'s is; a replace, rename or delete
  keeps the old text in `floti.db`'s `agent_versions`, never in the config
  folder (the newest 20 per agent), and `agents:restore` undoes the newest
  change only while its files are as that change left them. Every text is
  written whole beside its file and put in place in one step (a new one only
  where no file is), and a file that is a link is written through, keeping the
  link. `agents:addShipped` writes a shipped agent only where its file is
  absent. A host started with `FLOTI_CONFIG_READ_ONLY` refuses every change
  with a sentence and still lists, reads and watches. The folder is watched
  only while a client listens on `agents:changed`, which tells every listener
  the names whose files came, went or changed, the host's own writes and an
  outside editor's alike (`agent_definitions/watch.rs`). `agents:render`
  renders the instructions a client sends as `content:render` renders a
  note's draft, and reads and writes nothing; the desktop does not call it. A problem with one
  backend's `model` or `effort` entry names that backend.
- A person starts a session as an agent from a launcher (`session:launch`'s
  `agent`, protocol 2.3). The host composes it as it composes a child's
  (`server/hosted/as_agent.rs`): its body after the project's instructions,
  its model, effort, permission, tool rules and profile, with no child's
  section and nothing typed. A person is at it, so it is not launched
  unattended, and it counts toward no agent limit (its row has no
  `child_name`). `can_start: no` gives it no floti-agents; `worktree: yes`
  starts a new one in a new agent worktree named after the session, and
  outside a git repository refuses it with nothing started. Its `pi_extensions`,
  `pi_tools` (each `+name` or `-name`) and `pi_models` join the profile's Pi
  options: extensions add up, its word on a tool wins and its models replace
  (`PiOptions::joined`). Every launch carries them (`Composition::pi`); a
  backend other than Pi passes none and says nothing. When the launcher
  says what it chose (`chosen`), the profile, permission, model and effort are
  the request's own, each null for none; when it does not, the agent's fill
  what the request leaves out. The agent is on the session's row, and History
  gives a conversation the agent of its newest row. A resume from History
  (`history:resume`'s `agent`) and a restore compose it again from its file as
  it reads now. A resume of one that is gone or cannot be loaded is refused
  naming it. A restore of one that cannot be loaded is refused too: the
  restore offer names the problem (`agentProblem`), leaves the row unticked,
  and restores it without the agent only when asked (`withoutAgent`); a
  restore of one that is gone reopens it without the agent and says so. A
  session taken back from the keeper is composed by nothing: it never stopped.
- An agent file with a `command` line is a plain session a person starts from the
  launcher: `agents:list` gives it the plain backend (`shell`) alone, and a
  launch runs its line through the user's shell on the plain backend, with
  its `submit` and `stop` keys, in the folder picked
  (`command_agent_backend` in `server/hosted/children/commands.rs`). It gets
  no tools, rules, history or workspace parts, so a file that also names tool
  rules or a body is refused at launch, and the launcher says so before it
  starts and offers no profile, model, effort or mode. It takes no profile: a
  `profile` line beside `command` makes the file bad when it is read, and a
  launch that names a profile for it is refused. It keeps no
  conversation, so a resume of one is refused; and it takes no task, so
  `agents_start` refuses it (`agents_available` lists no backend for it).
- A child's backend (`backend_for` in `server/hosted/children.rs`,
  `children/choice.rs`) is chosen among the backends its agent lists that
  the host has, from what each can do (its rules, effort and instructions)
  and whether it can run here now (`agent/availability.rs`, read fresh for
  each start and each `agents_available`). A start reads that only of the
  backend it starts on: one it names, or, naming none, each that can run
  the agent in its order until one is Ready, so a sign-in check of a backend
  it passes by is never run. A start that names none takes the first that
  can run it and is Ready, then the first whose sign-in could not be told; a
  missing, signed-out, too-old (OpenCode 1) or not-set-up one (an agent whose
  own first-run setup is unfinished, such as agy before its onboarding) is
  never taken. A start
  that names one that is missing, too old, signed out or not set up is refused with
  that reason in one sentence naming its CLI, and never moved to another.
  `agents_available` lists for each agent the backends a start may take, in
  the order it takes them, and marks every backend that can run the agent
  `ready`, `signed-out`, `not-set-up`, `too-old`, `missing` or `unknown`, with the
  reason for one that cannot run here. A
  person's launch or reopen as an agent takes the same order, then falls to
  the first capable backend that is installed, and runs a backend it names
  whatever its state: its terminal says what is missing or lets the person
  sign in.
- Claude Code's own agents (its `agents/` files, chosen with `--agent`) are
  its subagents, and Floti calls them Subagents wherever it shows them (the
  profile editor and its view of what a profile composes), so the two never
  share a name.
