# Web Interface

Galactic War serves a browser UI. It does not currently expose a supported JSON
or WebSocket API for programmatic clients.

## Quick Start

From the repository root, enter `nix develop` and run `just serve`. Open
<http://127.0.0.1:3050/> to browse galaxies, register, or sign in. The server
listens only on loopback. See the [development guide](development.md#local-server-and-player-smoke)
for a free port, fresh state, or the automated smoke.

The Axum router in `crates/bin/src/main.rs` defines the current web routes.
The [authentication guide](../user-accounts/authentication.md) describes user
accounts and sessions.
