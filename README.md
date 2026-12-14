# minitokens

A small pinned window for [token-of-time](https://github.com/rollecode/token-of-time): today's tokens, the live rate, running agents and one plan's week with where it ends at this pace. A click opens the dashboard, a drag moves the window. macOS and Linux.

The window shows the server's `/mini.html`, so every machine that reports to the server counts.

## Setup

`~/.config/minitokens/config.toml`:

```toml
server = "http://127.0.0.1:8790"   # the token-of-time server, such as through an ssh tunnel
token = "..."                      # read_token from the server's server.toml
dashboard = "https://example.com"  # opened on a click, defaults to server
seat = "Claude Team seat"          # a plan reading's name, the fullest Claude plan when empty
```

## Build

```sh
cd src-tauri
CARGO_TARGET_DIR="$TMPDIR/minitokens-target" cargo tauri build --bundles app   # macOS
cargo tauri build --bundles deb                                                # Linux
```
