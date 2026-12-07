# List available recipes
default:
    @just --list

# Check the code format
fmt-check:
    cargo fmt --all -- --check

# Format the code
fmt:
    cargo fmt --all

# Run clippy: the kit builds with only its own Bevy features, so it must not
# lean on ones a game turns on
clippy:
    cargo clippy --all-targets -- -D warnings

# Run the tests
test:
    cargo test

# Everything CI checks
ci: fmt-check clippy test
