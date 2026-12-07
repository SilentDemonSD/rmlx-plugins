# Recipes run under sh (Git Bash on Windows).

default:
    @just --list

# What CI runs: format, lints, the wasm build and every plugin's test on the mock host
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo build --workspace --release --target wasm32-wasip2
    cargo test --workspace

# Build <plugin>'s release files into dist/<plugin>/: <plugin>.wasm, <plugin>.plugin.toml and SHA256SUMS
dist plugin:
    #!/usr/bin/env sh
    set -eu
    cargo build --release --target wasm32-wasip2 -p {{plugin}}
    out=dist/{{plugin}}
    rm -rf "$out" && mkdir -p "$out"
    cp "${CARGO_TARGET_DIR:-target}/wasm32-wasip2/release/{{plugin}}.wasm" "$out/"
    cp plugins/{{plugin}}/plugin.toml "$out/{{plugin}}.plugin.toml"
    cd "$out" && sha256sum {{plugin}}.wasm {{plugin}}.plugin.toml > SHA256SUMS

# Publish <plugin>'s release as the tag <plugin>-v<version>; by hand until the repository is public
release plugin: (dist plugin)
    #!/usr/bin/env sh
    set -eu
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' plugins/{{plugin}}/plugin.toml)
    gh release create "{{plugin}}-v$version" dist/{{plugin}}/* --title "{{plugin}} $version" --notes "{{plugin}} $version"
