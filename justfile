set positional-arguments

# List available commands.
default:
    @just --list

# Install frontend dependencies from the lockfile.
install:
    bun install --cwd web --frozen-lockfile

# Build the frontend and Rust server.
build: build-web build-server

build-web:
    bun run --cwd web build

build-server:
    cargo build -p falcon

# Build the UI and start Falcon (e.g. just run --no-open).
run *args: build-web
    cargo run -p falcon -- "$@"

# Start an offline workspace in a fresh seeded database for every run.
demo *args: build-web
    cargo run -p falcon -- --demo "$@"

# Seed a fresh offline database without starting the server.
seed *args:
    cargo run -p falcon-demo -- "$@"

# Inspect the existing workspace schema without migrating it.
db-status:
    cargo run -p falcon -- --db-status

# Apply pending workspace migrations and verify local storage.
db-check:
    cargo run -p falcon -- --check

# Run Vite with hot reload; run `just run --no-open` in another terminal.
dev:
    bun run --cwd web dev

# Run Rust tests.
test:
    cargo test --workspace

# Install Chromium for browser tests.
install-browser:
    cd web && bunx playwright install chromium

# Build and run browser tests; honors FALCON_BROWSER.
test-web *args: build
    bun run --cwd web test "$@"

# Test the real UI/API against a new Rust-seeded database, without browser mocks.
test-demo *args: build
    bun run --cwd web test:demo "$@"

# Format Rust and frontend source files.
fmt:
    cargo fmt --all
    bun run --cwd web format

# Check source formatting.
fmt-check:
    cargo fmt --all -- --check
    bun run --cwd web format:check

# Lint all Rust targets.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Run all checks, including builds and browser tests.
check: fmt-check lint test test-web test-demo
