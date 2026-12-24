# Development

_This section provides information for developers interested in contributing to Galactic War._

## Development Setup

### Prerequisites

- Git and Nix with flakes enabled. The development shell provides the pinned
  Rust toolchain, Just, cargo-nextest, and documentation tools.

### Clone and Build

```bash
# Clone the repository
git clone https://github.com/arcuru/galactic-war.git
cd galactic-war
nix develop

# List recipes (also: just --list)
just

# Build, test with Nextest, and run strict workspace Clippy
just dev

# Run pieces individually or check formatting without writing
just build
just test
just lint clippy
just fmt check

# Build the book (docs/book/) and Rust docs (target/doc/)
just docs
```

`just fmt` applies Rust and Nix formatting.

### Full Nix Check

From a clean checkout, run `just nix full` (or `nix develop -c just nix full`
if Just isn't installed). This runs `nix flake check` for the host system with
lock updates disabled. `just nix check` runs the same gate because the package
is itself a check. Use `just nix build` for the package alone, without a result link.

The gate builds the game, Rust docs and mdBook, checks formatting and strict
Clippy, runs pre-commit hooks and Nextest (including the in-memory player smoke),
and audits dependencies against the pinned RustSec database. On x86_64 Linux it
also runs Tarpaulin. No server or local database is needed. Nix uses tracked
sources and can reuse successful builds; cached tests do not run again.

To isolate a failure, list checks with `nix flake show` and build one directly,
for example `nix build --no-link -L .#checks.x86_64-linux.galactic-war-nextest`.

### Local Server and Player Smoke

`just dev` does not start the game. `just serve` listens only on IPv4 loopback
at <http://127.0.0.1:3050/> by default and keeps development state in
`.cache/galactic-war/dev.db` unless you set `DATABASE_URL`. Set `GWAR_PORT` to
change the port, or use `0` to have the OS select a free one.

```bash
# Automated smoke: no listener, fresh in-memory SQLite, nothing to reset
just smoke

# Manual browser session: free port and no files; open the logged URL
DATABASE_URL=sqlite::memory: GWAR_PORT=0 just serve
```

The smoke checks the HTML journey from registration through the authenticated
join and colony pages, then checks the player's system shows a queued Asteroid
Mine in galaxy stats. In a manual session, create a galaxy from the home page,
register a synthetic account, then join that galaxy from the dashboard. Choose
**Manage System**, **Build/Upgrade Structures**, and the mine's **Upgrade to
level 1** link. The galaxy stats show the construction icon for that system.

Stop the manual server with Ctrl-C; its in-memory state disappears when the
process exits. To reset the default **persistent development** database, stop
all processes using it first and remove only its database and SQLite sidecars
from the repository root:

```bash
rm -f -- .cache/galactic-war/dev.db .cache/galactic-war/dev.db-wal .cache/galactic-war/dev.db-shm
```

Do not reset a database with data you want to keep.

### Development Dependencies

The project uses several key Rust crates:

- **axum** - Web server framework
- **serde** - Serialization/deserialization
- **tokio** - Async runtime
- **serde_yaml** - YAML configuration parsing
- **indexmap** - Ordered maps for consistent iteration
- **sqlx** - Database access and migrations (optional, with 'db' feature)
- **chrono** - Date and time handling for persistence

## Project Structure

The project is organized as a Cargo workspace with two main crates:

### Library Crate (`crates/lib/`)

**Package name**: `galactic-war`  
Contains the core game logic as a reusable library:

- Galaxy and system management (`src/game_system.rs`)
- Resource calculations and event processing
- Database persistence layer (`src/db/`, `src/models/`)
- Application state management (`src/app.rs`)
- Configuration handling (`src/config.rs`)

### Binary Crate (`crates/bin/`)

**Package name**: `galactic-war-bin` (produces `galactic-war` binary)  
HTTP server that exposes the library through the web UI:

- Web server setup with Axum (`src/main.rs`)
- Browser routes and HTML handlers
- Configuration loading and environment setup

### Configuration System (`src/config.rs`)

Handles YAML-based game configuration:

- Galaxy parameters
- Structure definitions
- Resource and cost scaling
- Game mode customization

### System Implementation (`src/system.rs`)

Individual solar system logic:

- Structure management
- Event scheduling and processing
- Resource production
- Construction handling

### Database Persistence (`src/app.rs`, `src/persistence.rs`, `src/db/`, `src/models/`)

Real-time database persistence system (optional, enabled with 'db' feature):

**Application State Management (`src/app.rs`)**

- `AppState` coordinates between in-memory state and database
- Automatic galaxy loading from database when accessed
- Background persistence with configurable intervals
- Graceful degradation when database unavailable

**Persistence Manager (`src/persistence.rs`)**

- Background worker for periodic auto-saves
- Write coalescing and batching optimization
- Dirty tracking to minimize database writes
- Shutdown handling with final saves

**Database Layer (`src/db/`)**

- Database connection and migration management
- CRUD operations for galaxies, systems, structures, events
- SQLite integration with connection pooling
- Error handling and recovery

**Data Models (`src/models/`)**

- Database row structures for all entities
- Type conversion between database (i64) and game (usize) types
- Serialization support for complex game data

## Contributing Guidelines

### Code Style

- Follow standard Rust formatting (`just fmt`)
- Use meaningful variable and function names
- Add documentation comments for public APIs
- Include unit tests for new functionality

### Pull Request Process

1. Fork the repository
2. Create a feature branch
3. Implement your changes with tests
4. Update documentation if needed
5. Submit a pull request with clear description

### Issue Reporting

When reporting bugs or suggesting features:

- Provide clear reproduction steps
- Include relevant configuration details
- Describe expected vs. actual behavior
- Add screenshots if applicable

## Database Development

### Working with Database Persistence

**Environment Setup**

```bash
# Start the server with a persistent dev database under .cache/galactic-war/
just serve

# Or manually set environment variables
export DATABASE_URL=sqlite:.cache/galactic-war/dev.db
export GWAR_PERSISTENCE_ENABLED=true
export GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL=5  # Fast saves for development
export RUST_LOG=info
```

**Feature Flags (Library Crate)**

- `db`: Enables database persistence functionality (SQLite, migrations, auto-save)

The binary crate automatically includes database features by default.

**Database Migrations**

```bash
# Start the development server (runs migrations automatically)
just serve

# Check migration status
cargo install sqlx-cli
sqlx migrate info --source crates/lib/migrations --database-url sqlite:.cache/galactic-war/dev.db
```

**Development Database**

```bash
# Use custom database location
DATABASE_URL=sqlite:.cache/galactic-war/custom.db just serve
```

### Testing Database Features

**Database Test Coverage**

```bash
# Run all tests (database tests included in workspace)
cargo nextest run --workspace

# Run library tests only (includes database tests)
cargo nextest run -p galactic-war

# Run specific test modules
cargo nextest run -p galactic-war db::
cargo nextest run -p galactic-war app::tests
cargo nextest run -p galactic-war persistence::tests
```

**Test Database Isolation**

- Tests use in-memory SQLite databases (`sqlite::memory:`)
- Each test gets a fresh database instance
- No cleanup required between tests

**Adding Database Tests**

```rust
#[tokio::test]
async fn test_my_feature() {
    let db = Database::new_test().await;
    // Your test logic here
}
```

### Common Development Tasks

**Adding New Database Fields**

1. Update database models in `crates/lib/src/models/`
2. Create migration file in `crates/lib/migrations/`
3. Update CRUD operations in `crates/lib/src/db/`
4. Add test coverage
5. Update persistence logic if needed

**Debugging Persistence Issues**

```bash
# Enable detailed persistence logging
RUST_LOG=galactic_war::persistence=debug just serve

# Check database contents directly
sqlite3 .cache/galactic-war/dev.db ".tables"
sqlite3 .cache/galactic-war/dev.db "SELECT * FROM galaxies;"
```

**Performance Testing**

```bash
# Test with more frequent saves (just serve defaults to 5 seconds)
GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL=1 just serve

# Monitor save performance
RUST_LOG=galactic_war::persistence=info just serve
```

## Testing Strategy

### Unit Tests

```bash
# Run all tests across workspace
just test

# Run tests for specific crate
cargo nextest run --locked -p galactic-war
cargo nextest run --locked -p galactic-war-bin

# Run specific test module
cargo nextest run -p galactic-war system

# Run with output
just test --no-capture
```

### Integration Tests

The server embeds its galaxy creation config at build time; it does not accept a
`--config` argument. See [Galaxy Configuration](../game-details/galaxy-config.md).

### Configuration Testing

Create custom test configurations for specific scenarios:

```yaml
# test-config.yaml
system_count: 10
size: { x: 10, y: 10 }
systems:
  resources: { crew: 100, metal: 100, water: 100 }
  # ... minimal structure definitions
```

## Web Development

### Adding New Endpoints

1. Define the route in `crates/bin/src/main.rs`
2. Implement the handler function
3. Add appropriate error handling
4. Update the [web interface documentation](./api.md)
5. Add integration tests

## Performance Considerations

### Memory Usage

- Entire galaxy state is kept in memory
- Consider memory usage when adding features
- Use efficient data structures (Vec, HashMap)
- Avoid unnecessary cloning

### CPU Efficiency

- Event processing happens every tick
- Optimize hot code paths
- Use profiling tools to identify bottlenecks
- Consider batch processing for bulk operations

### Network Optimization

- Minimize HTTP response sizes
- Implement appropriate caching headers
- Consider request rate limiting

## Release Process

### Version Management

- Use semantic versioning (MAJOR.MINOR.PATCH)
- Tag releases in git
- Update CHANGELOG.md
- Consider feature flags for experimental features

### Deployment

- Docker containers for easy deployment
- Configuration via environment variables

The current binary listens only on loopback, including inside a container.
Ordinary Docker port publishing cannot reach the container's loopback listener.
Use `just serve` on the host for local browser development.

## Future Development Areas

### Priority Features

1. Fleet and combat system
2. User authentication
3. Multi-galaxy management improvements
4. Mobile optimization

### Technical Debt

- Improve error handling consistency
- Add more comprehensive logging
- Enhance test coverage
- Optimize performance bottlenecks

### Architecture Improvements

- Microservices architecture for scaling
- Advanced database features (PostgreSQL, compression)
- Caching layer for performance
- Load balancing for high availability

## Community

### Communication Channels

- **GitHub Issues** - Bug reports and feature requests
- **GitHub Discussions** - General discussion and questions
- **Pull Requests** - Code contributions and reviews

### Getting Help

- Check existing documentation
- Search through GitHub issues
- Create a new issue with detailed information
- Join community discussions

The Galactic War project welcomes contributions from developers of all skill levels. Whether you're fixing bugs, adding features, or improving documentation, your contributions help make the game better for everyone.
