<h1>🪟 minitokens</h1>

<p>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-1.3.6-e0794f?style=for-the-badge" alt="Version 1.3.6"></a>
  <img src="https://img.shields.io/badge/Tauri-24C8D8?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri">
  <img src="https://img.shields.io/badge/Rust-CE422B?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/macOS%20and%20Linux-333333?style=for-the-badge&logo=linux&logoColor=white" alt="macOS and Linux">
</p>

<p>
  <b>🔥 Today's tokens and your Claude Code sessions in one small window that stays on top.</b>
</p>

<img width="838" height="347" alt="image" src="https://github.com/user-attachments/assets/b84bd8b4-9b6c-4380-8a9c-4cff10d6232f" />

<p>
  <br>
  <b>Claude Code asks for permission, asks a question or finishes in some terminal on some machine, and you notice ten minutes later.</b> minitokens is a frameless window for [token-of-time](https://github.com/rollecode/token-of-time). It shows today's tokens, the running agents and one plan's week, and when a session on any connected host needs you, the window turns into that session's card and glows.
</p>

## Quick install with Claude Code or another AI agent

Paste this prompt into Claude Code or another coding agent:

```markdown
Clone https://github.com/rollecode/minitokens and install it by following its README.
It needs a running token-of-time server (https://github.com/rollecode/token-of-time).
If cargo or the Tauri CLI is missing, install Rust from https://rustup.rs and run cargo install tauri-cli.

Write ~/.config/minitokens/config.toml as the README's Setup section shows, with the server's
read_token as token and, to answer prompts from the window, its admin_token as admin.
Set the file to mode 600. Build and install the app as the README's Build section shows.
Then open the window's settings (the cog) and connect each host that runs Claude Code.
Do not print any tokens in the chat.
```

## Features

### 🔥 Tokens today

Today's tokens with the dashboard's fire and trend, how many agents run right now, and one plan's week with the pace line and where it ends tomorrow at 06:00. Pick the plan from the menu beside its name. Drag anywhere on the card to move the window. The arrow beside the cog opens the dashboard.

### 🔔 Questions and notices

When a Claude Code session needs you, its card takes over the window: permission prompts, questions, sessions waiting for input, finished turns and errors. Each card names the project, the machine and your last prompt in that session, so you know which terminal it is. Several cards page with ‹ ›.

### ✅ Answer from the window

Allow or deny a permission prompt, or pick a question's answer, without leaving what you are doing. The reply goes back to the waiting session. Answering in the terminal still works and clears the card.

### 🌟 Glow and sound

A card glows and pulses: yellow while a session waits on you, green when it finished, red on an error. Each kind can play a sound. The window grows and shrinks smoothly and the card stays where you put it.

### 🖥️ Open the session

Open brings the session's terminal forward and clears the card. A session on this computer jumps to its WezTerm pane. A session on another host opens a terminal that is ssh'd into that host, in the session's folder.

### ⚙️ Hosts and notifications

The cog opens settings. Connect or disconnect each host's Claude Code hooks with one click, add a host by its ssh name, and choose which hosts and which kinds of card notify you.

Settings also has Open at login and 3 window/tray switches:

- Show icon in Dock (taskbar on Linux), off by default
- Show icon in menu bar (tray on Linux), off by default. Its menu has these switches, Settings and Quit
- Close to menu bar (tray on Linux), on by default. The close button hides the window and leaves the icon in the menu bar/tray, and sounds stay silent until you show the window again. Switch it off and the close button quits the app

## Architecture

```mermaid
flowchart TB
  hosts["Claude Code on each host<br/>token-of-time hook"]
  server[("token-of-time server")]
  window["minitokens window<br/>shows the server's /mini.html"]
  shell["minitokens app<br/>hosts, sounds, terminals"]

  hosts -->|POST /api/hooks| server
  server -->|live updates| window
  window -->|answers| server
  window --> shell
  shell -->|ssh: token-of-time hooks install| hosts
```

The window is the server's own `/mini.html`, so every machine that reports to the server counts. The app around it does what a web page cannot: it installs hooks over ssh, plays sounds and opens terminals.

## Setup

`~/.config/minitokens/config.toml`, mode 600:

```toml
server = "http://127.0.0.1:8790"   # the token-of-time server, such as through an ssh tunnel
token = "..."                      # read_token from the server's server.toml
admin = "..."                      # admin_token, to answer prompts from the window; leave out to only watch
dashboard = "https://example.com"  # opened by the arrow button, defaults to server
seat = "Claude Team seat"          # a plan reading's name, the fullest Claude plan when empty

[[hosts]]
name = "laptop"                    # this computer: no ssh
config = "~/.config/token-of-time/collector.toml"

[[hosts]]
name = "homeserver"
ssh = "homeserver"                 # an ssh host from ~/.ssh/config, reached with your keys
```

Each host needs the token-of-time binary and a collector config. Settings adds hosts and writes this file for you.

### Sounds

The app ships no sounds. Put your own `.wav` files in `~/.config/minitokens/sounds/`: `approval.wav` for permission prompts, `question.wav` for questions and waiting sessions, `finish.wav`, `error.wav`, and `approve.wav` after you answer. Missing files stay silent. Sounds also stay silent in meetings, when another app uses the microphone or the camera (CoreAudio/CoreMediaIO on macOS, PipeWire on Linux), and while Do Not Disturb is on (or Sleep on macOS; other Focus modes keep them; on Linux checks DMS, swaync, dunst, mako, and GNOME). Both have a switch in the settings and the menu bar/tray menu. macOS keeps the Focus status behind Full Disk Access: ticking "Mute on Do Not Disturb" opens that list, and the switch stays off until minitokens is on there.

### Terminals

Open uses WezTerm when it runs. On Linux without WezTerm it opens `$TERMINAL`, or foot.

## Install

Download from [Releases](https://github.com/rollecode/minitokens/releases/latest):

- macOS: the `.dmg`, or the zipped `.app`. The app is not signed, so clear the download flag once: `xattr -dr com.apple.quarantine /Applications/minitokens.app`
- Debian and Ubuntu: the `.deb`
- Arch: the `.pkg.tar.zst`, with `sudo pacman -U`
- Any Linux: the `.AppImage`

On a Mac, Open raises the session's own WezTerm window through System Events, so macOS asks once to let minitokens control your computer (Accessibility). Without it Open still brings WezTerm forward.

## Build

```sh
cd src-tauri
cargo tauri build --bundles app    # macOS: copy the .app from target/release/bundle/macos to ~/Applications
cargo tauri build --bundles deb    # Linux, or cargo build --release --features tauri/custom-protocol for the bare binary
```

Linux needs WebKitGTK 4.1 and a compositor with transparent windows. Wayland does not let a window place itself, so there the glow spreads to the right and below the card only.

## Security

The window only lets the server's own pages call into the app. Host names are checked so they cannot pass as ssh options or shell words, and session folders are quoted before they reach a remote shell. The admin token travels in the page address's fragment, which the browser never sends to the server.
