# Galactic War

A casual game of Galactic Conquest.

Status: Pre-pre-alpha. Test version on [test.galactic-war.com](https://test.galactic-war.com).

Inspired by [Inselkampf](https://ik-seite.de/en/index.php)

## Development

Enter the pinned toolchain with `nix develop`. Run `just` to list recipes and
`just dev` to build, run the workspace tests, and check Clippy without starting
the server. Use `just fmt check` for a read-only formatting check and `just docs`
to build the mdBook and Rust docs.

Start the development server explicitly with `just serve`. It listens on all
interfaces on port 3050, so run it only in a trusted environment.
See the [development guide](docs/src/technical/development.md) for details.

## Repository

Please open issues and pull requests on [GitHub](https://github.com/arcuru/galactic-war).
