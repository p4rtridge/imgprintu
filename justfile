# List available recipes
default:
    @just --list

# Run Clippy linter across all targets
lint:
    cargo clippy --all-targets -- -D warnings

# Run Rust formatter and Clippy linter for the Node.js bindings crate
lint-node:
    cargo fmt --manifest-path foreign/nodejs/Cargo.toml --check
    cargo clippy --manifest-path foreign/nodejs/Cargo.toml --all-targets -- -D warnings

# Run Rust and Node.js tests for the Node.js bindings
test-node:
    cargo test --manifest-path foreign/nodejs/Cargo.toml
    cd foreign/nodejs && yarn build && yarn test
