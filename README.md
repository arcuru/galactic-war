# Galactic War

A casual game of Galactic Conquest.

Status: Pre-pre-alpha. Test version on [test.galactic-war.com](https://test.galactic-war.com).

Inspired by [Inselkampf](https://ik-seite.de/en/index.php)

## Development

Enter the pinned toolchain with `nix develop`. Run `just` to list recipes and
`just dev` to build, run the workspace tests, and check Clippy without starting
the server. Use `just fmt check` for a read-only formatting check and `just docs`
to build the mdBook and Rust docs. Run `just nix full` for the complete
[local Nix gate](docs/src/technical/development.md#full-nix-check) without writing build outputs to the checkout.

Start the loopback-only development server with `just serve` and open
<http://127.0.0.1:3050/>. For a fresh session on a free port, run
`DATABASE_URL=sqlite::memory: GWAR_PORT=0 just serve` and open the URL it prints.
Run `just smoke` to exercise registration, joining a galaxy, and queuing an
Asteroid Mine without a listener or database files. See the
[development guide](docs/src/technical/development.md#local-server-and-player-smoke) for reset instructions.

## Repository

Please open issues and pull requests on [GitHub](https://github.com/arcuru/galactic-war).
