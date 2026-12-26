# Galactic War

A casual game of Galactic Conquest.

Status: Pre-pre-alpha. Test version on [test.galactic-war.com](https://test.galactic-war.com).

Inspired by [Inselkampf](https://ik-seite.de/en/index.php)

## Development

From the repository root, with Nix flakes enabled:

```sh
nix develop   # Enter the pinned development shell
just dev      # Build, test and run Clippy; no server
just nix full # Run the full local Nix gate
just smoke    # Exercise the player journey in memory; no server
```

Run `just serve` and open <http://127.0.0.1:3050/>. For a fresh session
on a free loopback port, run `DATABASE_URL=sqlite::memory: GWAR_PORT=0 just serve`
and open the URL it prints.

See the [development guide](docs/src/technical/development.md) for database
reset, formatting and documentation builds.

## Repository

Please open issues and pull requests on [GitHub](https://github.com/arcuru/galactic-war).

## License

Copyright (c) 2024 Patrick Jackson.

Galactic War is licensed under the [GNU Affero General Public License](LICENSE),
version 3 or (at your option) any later version (`AGPL-3.0-or-later`).
The [documentation's third-party notices](docs/src/licenses.md) cover the bundled
Mermaid assets, which retain their own licenses.
