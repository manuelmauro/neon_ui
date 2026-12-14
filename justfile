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

# Run the tests. A snapshot that doesn't match fails, and nothing is
# written: `just snapshots` to see and take the change.
test:
    INSTA_UPDATE=no cargo test

# Run the tests, and review each changed snapshot (`tests/snapshots/`):
# needs `cargo install cargo-insta`
snapshots:
    cargo insta test --review

# Everything CI checks
ci: fmt-check clippy test

# Mutants in the lines this branch changes; run before pushing a change to
# the kit. Configured by .cargo/mutants.toml.
mutants-diff:
    @mkdir -p target
    git diff origin/main... > target/mutants.diff
    cargo mutants --in-diff target/mutants.diff

# The full mutation sweep: every survivor is a behaviour no test pins
mutants:
    cargo mutants
