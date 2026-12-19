# The kits' crates, for the recipes that name them, which look for mutants.
# The showcase needs a window and rendering, so it is left out, and so are
# ui_testkit and screens: they are what the tests are written with, not what
# they check. The tests in screens run against each mutant all the same
# (`test_package` in .cargo/mutants.toml)
kits := "-p headless_ui -p neon_ui -p pastel_ui"

# List available recipes
default:
    @just --list

# Check the code format
fmt-check:
    cargo fmt --all -- --check

# Format the code
fmt:
    cargo fmt --all

# The kits must not lean on a Bevy feature a game may not turn on. The
# first run builds them with only their own: the default members leave the
# showcase out, and without `--all-targets` so are the dev-dependencies,
# which turn on `debug`. The tests and the showcase are linted after.
#
# Run clippy on the kits alone, on their tests, and on the showcase
clippy:
    cargo clippy -- -D warnings
    cargo clippy --all-targets -- -D warnings
    cargo clippy -p showcase --all-targets -- -D warnings

# A snapshot that doesn't match fails, and nothing is written: `just
# snapshots` to see and take the change. The showcase's tests play what
# `just bench-render` times, with no window. They build Bevy again with all
# of its features, as `just clippy` only checks it: a long first build.
#
# Run the tests of the kits, the benchmarks and the showcase
test:
    INSTA_UPDATE=no cargo test
    cargo test -p showcase

# Run the tests, and review each changed snapshot (`tests/snapshots/`):
# needs `cargo install cargo-insta`
snapshots:
    cargo insta test --review

# Everything CI checks
ci: fmt-check clippy test

# Mutants in the lines this branch changes; run before pushing a change to
# the kits. Configured by .cargo/mutants.toml.
mutants-diff:
    @mkdir -p target
    git diff origin/main... > target/mutants.diff
    cargo mutants {{kits}} --in-diff target/mutants.diff

# The full mutation sweep: every survivor is a behaviour no test pins
mutants:
    cargo mutants {{kits}}

# `just bench idle` runs those whose name has "idle". To compare a change,
# on one quiet machine: `just bench --save-baseline before`, then, with the
# change, `just bench --baseline-lenient before`. (Plain `--baseline` stops
# at the first benchmark the change adds, since it has nothing saved.)
# Baselines are kept in this checkout's target/criterion: to compare two
# checkouts, set CRITERION_HOME to one directory for both.
#
# Time whole frames, with nothing drawn
bench *args:
    cargo bench -p benches --bench frames -- {{args}}

# Count what frames and screens allocate, with nothing drawn
bench-memory:
    cargo bench -p benches --bench memory

# Opens a window for about twenty seconds: keep it in view, and leave the
# machine alone. Writes frame times, start-up and memory to `out`, a file
# for each screen. To compare a change, on one quiet machine:
# `just bench-render neon before.json`, then, with the change,
# `just bench-render neon after.json`.
#
# Time a screen (pastel, neon or gallery) drawn for real
bench-render screen="pastel" out=("target/bench-render-" + screen + ".json"):
    @mkdir -p {{parent_directory(out)}}
    cargo run --release -p showcase -- {{screen}} --bench {{out}}
    cat {{out}}

# Look at a showcase screen (pastel, neon or gallery; needs a window)
showcase kit="pastel":
    cargo run -p showcase -- {{kit}}

# Build the showcase for the web into target/web (needs wasm-bindgen-cli,
# the version in Cargo.lock)
web:
    cargo build -p showcase --target wasm32-unknown-unknown
    wasm-bindgen --target web --no-typescript --out-dir target/web --out-name showcase target/wasm32-unknown-unknown/debug/showcase.wasm
    cp web/index.html target/web/

# Screenshot a showcase screen in headless Chrome, at 2× on a phone-width
# page tall enough for the whole screen: `just screenshot neon`
screenshot kit="pastel" out="target/web/showcase.png" height="1080": web
    scripts/screenshot.sh {{kit}} {{out}} {{height}}
