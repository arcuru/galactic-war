# Development

## Quick Start

Get the source from [GitHub](https://github.com/arcuru/galactic-war). From the
repository root, run the following with Nix flakes enabled:

```sh
nix develop
just dev
just nix full
```

The shell provides the pinned Rust toolchain, Just, Nextest and mdBook tools.
`just` lists the recipes. `just dev` builds the workspace, runs the tests and
checks Clippy without starting the server. Run `just fmt check` to verify Rust
and Nix formatting without editing files.

Run `just docs` to build the book and both Rust API indexes:

- Book: `docs/book/index.html`
- Library: `target/doc/galactic_war/index.html`
- Binary: `target/bin-docs/doc/galactic_war/index.html`

If you set `CARGO_TARGET_DIR`, it replaces `target` in both API paths. The two
Rust targets share the crate name `galactic_war`, so their indexes are built
separately.

## Full Nix Check

`just nix full` runs the host system's flake checks without updating
`flake.lock`. It builds the game, Rust docs and mdBook, checks formatting and
strict Clippy, runs pre-commit hooks and Nextest, and audits dependencies
against the pinned RustSec database. It also runs Tarpaulin on x86_64 Linux.
The gate needs no server or local database. Nix uses Git-tracked sources, so
add new source files to Git before checking them. Cached checks do not rerun.

The pinned RustSec scan checks `Cargo.lock` against known security advisories; it
is separate from crates.io index-based checks for yanked crate versions. When
index entries are missing, yank status for those crates is unknown. A successful
Nix gate therefore does not establish that every locked crate is not yanked.

GitHub Actions builds and tests the Rust workspace and checks Rust formatting
and Clippy. It does not run this full Nix gate.

## One-Colony Replay Tests

From the repository root, enter the Nix development shell and run the
`colony_replay` integration test target:

```sh
nix develop
just test --test colony_replay
```

Nextest should report three passing tests. Each uses a fresh in-memory galaxy
with Blitz rules and only one possible colony site:

- `fixed_tick_mine_replay`: Repeating the same tick-0 Asteroid Mine order and
  observations produces the same trace. The order queues construction, then
  completes at tick 100 with a level-1 Mine and higher metal production. The
  idle control has no build and no increase in production.
- `rejected_mine_order_advances_replay`: A second Mine order at tick 99 is
  rejected because construction is already queued, but still advances the
  simulation like a details read at that tick. Omitting the tick-99 input
  changes the metal balance at tick 100 even though the Mine still completes.
- `same_tick_build_replay_depends_on_input_order`: At tick 0, the first order
  (Asteroid Mine or Water Harvester) queues and completes, and the second is
  rejected. Reversing the order changes which structure completes even though
  the two runs debit the same resources.

To reproduce a trace, a replay consumer needs inputs in order, including reads
that advance time, and command outcomes to check what was accepted or rejected.
Ticks alone don't break ties, and a rejected command can still change state.
Final balances can't tell you which structure was queued or which order failed.
These tests exercise only the in-memory simulation. They don't test persistence,
a replay recorder, player-facing replay, or Eidetica integration.

### Opt-in Eidetica Reopen Test

From the repository root in `nix develop`, run:

```sh
just eidetica-reopen
```

The recipe uses a separate Cargo workspace and lockfile under
`tools/eidetica-reopen/`. The first run may need network access to fetch the
pinned Eidetica revision and crates. No sibling checkout, server, or credentials
are needed. This test is not part of `just dev` or CI.

A single writer commits the one-site Blitz initialization and the ordered Mine
build at tick 0 and details reads at ticks 99, 100 and 162 to an Eidetica DocStore
in a temporary SQLite database. It stores inputs only, not snapshots or
outcomes. After dropping the writer handles, the test reopens the database,
checks the recovered inputs and replays them into a fresh galaxy. It compares
each step with an in-memory run and checks that removing the tick-99 read
changes metal at tick 100.

This checks a clean reopen in one process, not crash recovery, sync, multiple
writers, or recovery after cache loss. The test records are not a production
replay format and do not change how the server saves games.

## Local Server and Player Smoke

Run `just serve` and open <http://127.0.0.1:3050/>. The server binds only to
IPv4 loopback. This recipe keeps state in `.cache/galactic-war/dev.db` by
default.

For a clean session without touching that file, run:

```sh
DATABASE_URL=sqlite::memory: GWAR_PORT=0 just serve
```

Open the URL printed by the server. Port `0` asks the OS to pick a free port.
Create a galaxy from the home page, register a test account and join the galaxy
from the dashboard. Choose **Manage System**, then **Build/Upgrade Structures**,
and follow the Asteroid Mine's **Upgrade to level 1** link. The galaxy stats
show a construction icon for your system while the upgrade is queued.

Stop the server with Ctrl-C. In-memory state disappears when the process
exits. To reset the default file-backed database, stop every process using it,
then run this from the repository root. This deletes local development data:

```sh
rm -f -- .cache/galactic-war/dev.db .cache/galactic-war/dev.db-wal .cache/galactic-war/dev.db-shm
```

Run `just smoke` for an automated version of this player journey. It tests the
HTML routes in-process with fresh SQLite state, without a listener or database
files.

## Where to Make Changes

- `crates/lib/` contains game rules, accounts and SQLite persistence; the
  schema lives in `crates/lib/migrations/`.
- `crates/bin/` contains the Axum router, HTML handlers and player smoke test.
- `docs/src/` contains this book.

See [Database Persistence](persistence.md) for runtime settings and [Galaxy
Configuration](../game-details/galaxy-config.md) for the embedded rules for
new galaxies. Open issues and pull requests on [GitHub](https://github.com/arcuru/galactic-war).
Include reproduction steps for bugs and update tests and docs when behavior
changes.
