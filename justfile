# List available recipes
default:
    @just --list

# Check the code format
fmt-check:
    cargo fmt --all -- --check

# Format the code
fmt:
    cargo fmt --all

# Run clippy on every crate: the kits build with only their own Bevy
# features, so they must not lean on ones a game turns on
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Run the tests of every crate
test:
    cargo test --workspace

# Everything CI checks
ci: fmt-check clippy test

# Look at pastel_ui (needs a GPU and a window)
showcase:
    cargo run -p pastel_ui --example showcase

# Mutants in the lines this branch changes; run before pushing a change to
# the kits. Configured by .cargo/mutants.toml.
mutants-diff:
    @mkdir -p target
    git diff origin/main... > target/mutants.diff
    cargo mutants --workspace --in-diff target/mutants.diff

# The full mutation sweep: every survivor is a behaviour no test pins
mutants:
    cargo mutants --workspace
