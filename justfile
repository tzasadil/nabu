# Bind-mount skill folders into ~/.agents/skills
mount-skills:
    scripts/mount-skills.sh

# Install the nabu binary from this checkout into ~/.cargo/bin.
# Reuses target/release: `cargo install --path` builds in the workspace target folder.
install:
    cargo install --locked --path .
