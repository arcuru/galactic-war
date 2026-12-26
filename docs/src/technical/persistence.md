# Database Persistence

The server uses SQLite via SQLx. On startup it opens the database and applies
[`crates/lib/migrations/`](https://github.com/arcuru/galactic-war/tree/main/crates/lib/migrations).
Those migrations define the schema for galaxies, systems, structures, events,
users, galaxy accounts and sessions.

The game works on galaxy state in memory. With persistence enabled, it loads
saved galaxies on startup and saves dirty state periodically. Creating a galaxy
stores its YAML configuration and generated systems in one transaction. On
startup, only stored systems are loaded; missing systems are not regenerated.
Restarting with a rebuilt server does not replace the rules of existing galaxies.
Stopping the server with Ctrl-C does not force a final save.

Joining a galaxy saves the account, owned home system, and starting structure
levels in one transaction. A rejected join does not consume a site or reserve
an account name. A successful join does not need to wait for the next autosave
to survive a restart.

## Runtime Settings

| Variable                              | Binary default           | Purpose                                  |
| ------------------------------------- | ------------------------ | ---------------------------------------- |
| `DATABASE_URL`                        | `sqlite:galactic_war.db` | SQLite database URL                      |
| `GWAR_PERSISTENCE_ENABLED`            | `true`                   | Enable SQLite and the persistence worker |
| `GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL` | `30`                     | Seconds between background save checks   |

`just serve` defaults to `sqlite:.cache/galactic-war/dev.db` and a five-second
save interval unless overridden. The binary does not load `config.yaml` or
accept a `--config` option. That file is an example for the library's YAML
loader. The rules for creating new galaxies come from a
[separate, embedded configuration](../game-details/galaxy-config.md).

Use `DATABASE_URL=sqlite::memory:` for temporary SQLite state. Do not disable
persistence for the player journey: registration, sign-in and joining a galaxy
need the database even when it is in memory. See the [development guide](development.md#local-server-and-player-smoke)
for the local server, reset instructions and smoke test.
