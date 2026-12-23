# Web Interface

Galactic War serves a browser UI. It does not currently expose a supported JSON
or WebSocket API for programmatic clients.

## Quick Start

From the repository root, enter `nix develop` and run `just serve`. Open
<http://localhost:3050/> to browse galaxies, register, or sign in. The server
listens on all interfaces on port 3050; only run it in a trusted environment.

The Axum router in `crates/bin/src/main.rs` defines the current web routes.
The [authentication guide](../user-accounts/authentication.md) describes user
accounts and sessions.
