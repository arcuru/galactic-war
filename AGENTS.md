# Galactic War

- `crates/lib/` contains the game, accounts and SQLite persistence.
- `crates/bin/` contains the Axum browser UI and player smoke test.
- `docs/src/` contains the mdBook. Keep current behavior separate from proposals.

Use the [README quick start](README.md#development) from the repository root
and the [development guide](docs/src/technical/development.md) for local
verification. Use the recipes in `justfile` rather than copying their commands,
and use disposable state when exercising the server.
