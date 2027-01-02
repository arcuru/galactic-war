# Run `just` to see available recipes.

[private]
default:
    @just --list

# Build, test, and lint the workspace without starting the server.
dev: build test (lint "clippy")

# Build the package or run all host checks (including the package).
nix action="check":
    #!/usr/bin/env bash
    set -e
    case {{quote(action)}} in
        build) nix build --no-update-lock-file --no-link -L ;;
        check|full) nix flake check --no-update-lock-file -L ;;
        *) echo 'Usage: just nix [build|check|full]' >&2; exit 1 ;;
    esac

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
    # Both targets document as `galactic_war`, so keep their outputs separate.
    cargo doc --locked --no-deps -p galactic-war --lib
    cargo doc --locked --no-deps -p galactic-war-bin --bin galactic-war --target-dir "${CARGO_TARGET_DIR:-target}/bin-docs"

# Generate an HTML coverage report in target/coverage.
coverage:
    cargo tarpaulin --locked --workspace --out html --output-dir target/coverage

# Exercise the player HTML journey in-process with fresh in-memory SQLite.
smoke:
    cargo test --locked -p galactic-war-bin smoke::player_journey -- --exact

# Opt in to the one-colony Eidetica/SQLite reopen integration test.
eidetica-reopen:
    cargo test --locked --manifest-path tools/eidetica-reopen/Cargo.toml --test colony_reopen

# Start the loopback-only dev server (GWAR_PORT=0 selects a free port).
serve:
    DATABASE_URL="${DATABASE_URL:-sqlite:.cache/galactic-war/dev.db}" \
      GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL="${GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL:-5}" \
      RUST_LOG="${RUST_LOG:-info}" \
      cargo run --locked --bin galactic-war
