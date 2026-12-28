# List available recipes
default:
    @just --list

# Run Clippy linter across all targets
lint:
    cargo clippy --all-targets -- -D warnings
