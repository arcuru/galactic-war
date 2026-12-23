# Run `just` to see available recipes.

[private]
default:
    @just --list

# Build, test, and lint the workspace without starting the server.
dev: build test (lint "clippy")

# Build the workspace (pass --release for an optimized build).
build *args:
    cargo build --locked --workspace {{args}}

# Run workspace tests with Nextest.
test *args:
    cargo nextest run --locked --workspace {{args}}

# Run Clippy across the workspace and deny warnings.
lint tool="clippy":
    @test {{quote(tool)}} = clippy || { echo 'Usage: just lint clippy' >&2; exit 1; }
    cargo clippy --locked --workspace --all-targets -- -D warnings

# Format Rust and Nix files, or use `just fmt check` to check without writing.
fmt mode="write":
    #!/usr/bin/env bash
    set -e
    case {{quote(mode)}} in
        write)
            cargo fmt --all
            alejandra .
            ;;
        check)
            cargo fmt --all -- --check
            alejandra --check .
            ;;
        *) echo 'Usage: just fmt [write|check]' >&2; exit 1 ;;
    esac

# Build the mdBook and Rust API documentation.
docs:
    mdbook build docs
    cargo doc --locked --workspace

# Generate an HTML coverage report in target/coverage.
coverage:
    cargo tarpaulin --locked --workspace --out html --output-dir target/coverage

# Start the dev server on all interfaces (port 3050) with a persistent SQLite DB.
serve:
    DATABASE_URL="${DATABASE_URL:-sqlite:.cache/galactic-war/dev.db}" \
      GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL="${GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL:-5}" \
      cargo run --locked --bin galactic-war
