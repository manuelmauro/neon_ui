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

# Mutants in the lines this branch changes; run before pushing a change to
# the kit. Configured by .cargo/mutants.toml.
mutants-diff:
    @mkdir -p target
    git diff origin/main... > target/mutants.diff
    cargo mutants --in-diff target/mutants.diff

# The full mutation sweep: every survivor is a behaviour no test pins
mutants:
    cargo mutants
