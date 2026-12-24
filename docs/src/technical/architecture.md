# Architecture

`crates/bin/` builds the `galactic-war` server. Its Axum router in
`crates/bin/src/main.rs` serves HTML and accepts browser form submissions.
There is no supported JSON or WebSocket API. See the [web interface](api.md)
for the current browser routes.

`crates/lib/` contains the game rules and state. `game_system.rs` handles
resources, construction and events. `app.rs` coordinates the in-memory
state of multiple galaxies and their [SQLite persistence](persistence.md).
Accounts, sessions and system ownership also use SQLite.

For example, when a player requests an upgrade, the handler checks their
session and system ownership. The library checks whether the system can pay
for the upgrade and schedules the construction event. The persistence worker
saves changed state in the background.

New galaxies use the [embedded Blitz rules](../game-details/galaxy-config.md).
Existing galaxies load their own stored configuration. Runtime settings for the
server are separate from galaxy rules.
