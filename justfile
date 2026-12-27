# List available recipes
default:
    @just --list

# Run Clippy linter across all targets
lint:
    cargo clippy --all-targets -- -D warnings

# Generate test fixture image variants (forwards args to generate_fixtures)
generate-fixtures *args:
    cargo run --bin generate_fixtures -- {{args}}
