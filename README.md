<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-ship-dark.svg">
    <img src="assets/brand/lockup-ship.svg" alt="Floti" width="280">
  </picture>
</h1>

<p align="center">
  <strong>Your coding agents, on every computer you have, in one window.</strong>
</p>

<p align="center">
  <a href="https://floti.dev">floti.dev</a> ·
  <a href="#install">Install</a> ·
  <a href="https://github.com/floti-dev/floti/wiki">Wiki</a> ·
  <a href="https://github.com/floti-dev/floti/releases">Releases</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Floti is a desktop app for coding-agent sessions, such as
[Claude Code](https://claude.com/claude-code), Codex, Antigravity, Pi and OpenCode. It runs each
program's own terminal in a panel, keeps your sessions running when the app closes, and
shows the ones on your servers and WSL distros beside the ones on this PC.

Floti is Old Norse for a fleet, said FLOH-tee.

> [!NOTE]
> Floti is a personal project, shared as-is. I don't take pull requests,
> issues or feature requests, and it changes when I need it to. You're welcome
> to fork it under another name. Security reports go through
> [SECURITY.md](.github/SECURITY.md).

## Features

- **Sessions outlive the window.** Close the app, or let it crash, and your agents keep working.
- **Every computer in one window.** This PC, your servers over your own `ssh`, and your WSL distros.
- **The real terminal.** Claude Code runs in its own TUI, and Floti never draws over it.
- **Skills from every repo at once.** A profile starts a session with other projects' skills, roles and `CLAUDE.md` composed in.
- **History across every folder.** Search and resume any session you've run (Ctrl+H).
- **Files.** Browse and search a project, and read the Markdown and HTML your agents write, rendered.
- **A browser pane** your agents can drive.
- **Agents that start agents**, each in a panel you can watch.
- **Plugins, themes and workspace templates.** Plugins are built with the [plugin SDK](packages/plugin-sdk/README.md).

## Install

You need [Claude Code](https://claude.com/claude-code) installed and signed in.
Codex, Antigravity (`agy`), Pi and OpenCode 2 are optional: Floti offers each once it is
installed and signed in, and Antigravity once you have run `agy` once to
finish its own setup.

Install `floti` on every computer you want agents on. No admin rights needed.

```sh
# macOS, Linux and WSL
curl -fsSL https://floti.dev/install.sh | sh
```

```powershell
# Windows, in PowerShell
irm https://floti.dev/install.ps1 | iex
```

Setup offers to install the desktop app too. To add it later, run
`floti add desktop`, or download it from the
[latest release](https://github.com/floti-dev/floti/releases/latest):

| OS | File |
|---|---|
| Windows 10 or 11, x64 | `Floti-<version>-setup.exe`, or `Floti-<version>-portable.exe` |
| macOS, Apple Silicon | `Floti-<version>-arm64.dmg` |
| Linux x64, glibc 2.34+ | `Floti-<version>-linux-x64.AppImage` |

The app isn't signed with a paid certificate, so the first launch shows a warning:

- **Windows:** More info → Run anyway.
- **macOS:** System Settings → Privacy & Security → Open Anyway.
- **Linux:** on Ubuntu 23.10 and later, the browser pane stays off and shows the `sudo` command that turns it on.

Every release is built in CI from its tagged commit, with minisign signatures
and GitHub build attestations.

### Android app

Download the APK from
[Floti for Android 0.3.0](https://github.com/floti-dev/floti/releases/tag/mobile-v0.3.0)
on your phone and open it. Then, on your computer, open **Settings → Computers & phones →
Add phone** and scan the code with the app.

## Getting started

The first time Floti opens, a short walkthrough checks Claude Code, sets up a
workspace and shows you around the window. `floti doctor` checks Claude Code
from a terminal.

To add a server or WSL distro later, open **Settings → Computers & phones**. Floti reaches
a server through your own `ssh` login and can install `floti` there for you.

### Show what a script is doing

A script or program can show its state in Floti by printing one line, whether
an agent runs it as a command or you run it in a terminal:

```sh
# bash
printf '\033]7501;state=working:progress=40\007'
```

```powershell
# PowerShell
Write-Host -NoNewline "$([char]27)]7501;state=working:progress=40$([char]7)"
```

`state` is `working`, `blocked` (needs you), `idle`, `done` or `error`, and
`clear` takes it away. `progress` is a percent, and optional. The state goes
when the program ends. In a terminal, run a script as its own program, with
`bash build.sh` or `pwsh -File build.ps1`: one that runs inside the shell you
type in shows nothing.

## Updates

`floti` updates itself, checking at most once a day, and your sessions keep
running through it. Turn that off in **Settings → Updates**, or update by hand
with `floti update`, which updates the desktop app too.

`floti restart` restarts Floti, and your sessions keep running through that too.

## Privacy

There's no telemetry, no crash reporting and no account.

**The host's update check, at most once a day to floti.dev and to the
GitHub release it names, is the only request Floti makes on its own
initiative, but for one: on Linux, and on Windows where it has no
spelling checker for your language, the app downloads that language's
dictionary from Google once.
Everything else on the network happens because you asked for it: Check
now and Update ask the host to check or to update, the browser pane
fetches the page you navigate to, a plugin you added reaches the hosts
its manifest names, and a host you added on another computer is reached
through your own ssh, or the command you gave. With Allow phone access from
any network on, which it is not until you turn it on, the host contacts
all of iroh's public relays to find the nearest and stays connected to that
one, or uses only your own relay if you set one. A relay passes your phone's
traffic on and cannot read it. While a phone of yours has notifications on,
the host sends each one to Floti's push relay, or to the one you set, which
hands it to that phone's push service, Google's or Apple's. Both the relay
and the push service see that a message was sent and when, and only the
phone can read it. Speech dictation, which is off until you turn it on,
downloads its speech model from Hugging Face and its engine from GitHub
once, and then writes down what you say on that computer. Improved
dictation, off until you turn it on too, downloads a language model and
its engine from the same two places once, and runs on that computer.
llama.cpp, which runs local models, is downloaded from GitHub once, when you
ask for it, and runs the models on that computer. When it looks for local
models, Floti asks at ports 11434, 1234 and 8080 of that computer alone
whether Ollama, LM Studio or llama.cpp runs there, and asks any model server
whose address you added.**

**Floti listens only on this machine.** Its windows reach the local host over
the host's local socket, which only your OS account can open. The local host
listens on `127.0.0.1` for its sessions' agent tools and local models, behind a
token minted for each session and revoked when it ends, and holds no port for
them while no session can use either. llama.cpp's server listens there too
while a model is in use, and answers the host alone. Floti's own process
listens on `127.0.0.1` only for a port you forwarded from a session on another
computer, and closes it when that session ends. With Allow phone access from
any network on, the host also has a UDP port other computers can send to, so
that your phone can connect directly: it leads to this computer's own SSH
server, only for a phone that has the address the host gave it, and to the host
itself, only for a phone you added with a code the host showed. With Share web
pages on, which it is not until you turn it on, the Tailscale on that computer
opens the web pages your sessions serve there, and any other server of theirs
and any artifact that you or an agent shares, to everyone on your tailnet, and
the computer's name becomes public in certificate records. While an artifact is
shared, the host also listens on `127.0.0.1` to serve the shared artifacts and
nothing else. Nothing is public by itself: a public link is made only when you
or an agent asks for one, and anyone on the internet who has it can open that
server until it ends, or that artifact until the link is stopped.

Floti never reads your Claude Code, Codex, Antigravity, Pi, OpenCode or GitHub credentials. The details are in
[docs/SECURITY.md](docs/SECURITY.md).

## Uninstall

```sh
floti uninstall          # removes floti and the app, and keeps your data
floti uninstall --purge  # removes Floti's data and settings as well
```

Uninstalling ends running sessions, so run it from a terminal Floti didn't
start. Neither command touches `~/.claude`, `~/.ssh` or your repositories.

## Documentation

- [The wiki](https://github.com/floti-dev/floti/wiki): workspaces, templates, themes and writing plugins.
- [The plugin SDK](packages/plugin-sdk/README.md): manifests, the bridge and the `floti-plugin` CLI.
- [docs/](docs/): how Floti is built, starting with [ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Building from source

You need Node 22+, pnpm 10 and the Rust toolchain named in `rust-toolchain.toml`.

```sh
pnpm install
pnpm dev      # the app with hot reload, in its own data folder
pnpm check    # typecheck, lint and tests
pnpm build    # a production build
```

`pnpm dist:win`, `dist:mac` and `dist:linux` package the app, each on its own OS.

## License

[Apache 2.0](LICENSE), with [NOTICE](NOTICE). The license doesn't cover the
Floti name or logo. Third-party licenses ship in the app as
`THIRD-PARTY-NOTICES.txt`, and with each release as
`floti-<version>-THIRD-PARTY-NOTICES.txt`.
