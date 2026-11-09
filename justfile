# Peninsular development tasks.

# Run all continuous-integration checks.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo doc --workspace --no-deps

# Run the test suite.
test:
    cargo test --workspace

# Run Clippy.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format all Rust files.
fmt:
    cargo fmt --all

# Build workspace documentation.
docs:
    cargo doc --workspace --no-deps

# Clean build artifacts.
clean:
    cargo clean
