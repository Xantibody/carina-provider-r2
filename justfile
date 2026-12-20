set shell := ["bash", "-euo", "pipefail", "-c"]

default_branch := "main"

# List recipes
default:
    @just --list

# Everything CI runs. CI calls this recipe and nothing else.
check: fmt-check lint test build-wasm

# Format every file treefmt knows
fmt:
    treefmt

# Fail when a file is unformatted. treefmt rewrites it first, so `git diff` shows the fix.
fmt-check:
    treefmt --ci

# Static analysis, warnings are errors
lint: lint-nix lint-rust lint-rust-wasm lint-rust-deny lint-actions lint-spelling lint-adr lint-layout

# Imports point one way: resources call the Cloudflare service, never the reverse (docs/adr/0005)
lint-layout:
    #!/usr/bin/env bash
    set -euo pipefail
    if rg -n --glob 'src/service/**/*.rs' 'crate::(resource|R2Provider)\b' .; then
        echo 'error: src/service must not import crate::resource or crate::R2Provider; take the value as an argument' >&2
        exit 1
    fi

# ADR files are named NNNN-kebab-title.md and each number is used once
lint-adr:
    #!/usr/bin/env bash
    set -euo pipefail
    dir=docs/adr
    test -d "$dir" || { echo "$dir: missing; create it with template.md" >&2; exit 1; }
    if bad=$(ls "$dir" | grep -Ev '^([0-9]{4}-[a-z0-9-]+\.md|template\.md)$'); then
        echo "$dir: rename $bad to NNNN-kebab-title.md (lowercase ASCII, next free number)" >&2
        exit 1
    fi
    if dup=$(ls "$dir" | grep -Eo '^[0-9]{4}' | sort | uniq -d | grep .); then
        echo "$dir: number $dup is used twice; give the newer record the next free number" >&2
        exit 1
    fi

# Nix anti-patterns statix cannot rewrite, and deadnix skips without a HACK
lint-nix: (lint-comments "#" "*.nix")
    statix check .
    git ls-files -z '*.nix' | xargs -0 awk 'FNR == 1 { prev = "" } /#[[:space:]]*deadnix:[[:space:]]*skip/ && prev !~ /HACK\(https?:\/\// { printf "%s:%d: deadnix: skip needs a HACK(<issue URL>) comment on the line above. Prefer deleting the binding.\n", FILENAME, FNR; bad = 1 } { prev = $0 } END { exit bad }'

# Type-check and lint every host target. Clippy runs `check`, so no separate `cargo check` is needed.
lint-rust: lint-rust-inner-allow lint-rust-ignore (lint-comments "//" "*.rs")
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# The component's own target: code under cfg(target_arch = "wasm32") compiles only here
lint-rust-wasm:
    cargo clippy --workspace --target wasm32-wasip2 --all-features --locked -- -D warnings

# Inner #![allow] is invisible to clippy::allow_attributes.
lint-rust-inner-allow:
    #!/usr/bin/env bash
    set -euo pipefail
    if rg -n --glob '*.rs' '^\s*#!\[allow\(' .; then
        echo 'error: use #![expect(<lint>, reason = "HACK(<issue URL>): ...")] instead of #![allow]; expect fails once the violation is gone' >&2
        exit 1
    fi

# An ignored test names the issue for the environment it cannot run in.
lint-rust-ignore:
    #!/usr/bin/env bash
    set -euo pipefail
    if rg -n --glob '*.rs' '#\[ignore\b' . | rg -v '#\[ignore\s*=\s*"HACK\(https?://[^)\s]+\)'; then
        echo 'error: a flaky test is fixed or deleted, never ignored. A test the environment cannot run (an OS, an outside service): #[ignore = "HACK(<issue URL>): <environment>"]' >&2
        exit 1
    fi

# Licenses, bans and sources; these change only with the code, unlike advisories
lint-rust-deny:
    cargo deny check bans licenses sources

# RustSec advisories. Fetches the database on every run, so CI runs it on a schedule instead of in check.
audit-rust:
    cargo deny check advisories

# Workflows: template injection and unpinned actions
lint-actions:
    zizmor --offline .

# Misspelled identifiers, comments and docs
lint-spelling:
    typos

# Warn about anchors and TODOs the change adds. Warn-only: a new check fails only after running on real changes without a false alarm
lint-comments marker +globs:
    #!/usr/bin/env bash
    set -euo pipefail -o noglob
    base="${LINT_BASE:-}"
    if [ -z "$base" ] && ! base=$(git merge-base HEAD origin/{{ default_branch }} 2>/dev/null); then
        base=""
    fi
    # AIDEV-NOTE: GitHub sends an all-zero `before` on the first push of a branch, and a clone whose remote has no default branch yet has no merge-base; with no base every line is new.
    case "$base" in "" | 0000000000000000000000000000000000000000) base=$(git hash-object -t tree /dev/null) ;; esac
    git diff -U0 "$base" -- {{ globs }} | awk -v m='{{ marker }}' '
        /^\+\+\+ / { file = substr($0, 7); next }
        !/^\+/ { next }
        { line = substr($0, 2); i = index(line, m); why = "" }
        i == 0 { next }
        { c = substr(line, i + length(m)) }
        c ~ /AIDEV-NOTE/ { why = "new AIDEV-NOTE: would a type, a lint rule or another API remove what it explains? Keep it only for a constraint from outside the code or a rejected alternative" }
        c ~ /HACK\(/ && c !~ /HACK\(https?:\/\// { why = "HACK( without an issue URL: HACK(<issue URL>): <what to remove once it is fixed>" }
        c ~ /(^|[^A-Za-z])(TODO|FIXME)([^A-Za-z]|$)/ { why = "a TODO/FIXME is not an anchor: file an issue, or write HACK(<issue URL>)" }
        why != "" { printf "warn: %s: %s\n  %s\n", file, line, why > "/dev/stderr" }'

# Run the whole test suite
test: test-rust

# Unit, integration and doc tests. No --all-targets here: with it, `cargo test` skips doctests.
test-rust:
    cargo test --workspace --all-features --locked

# Build the provider component for its real target, the way a release does without the optimizer
build-wasm:
    cargo build --workspace --target wasm32-wasip2 --locked

# Build the component users install and print its path. CI uploads it; a release attaches it.
component:
    cargo build --release --target wasm32-wasip2 --locked
    @echo target/wasm32-wasip2/release/carina-provider-r2.wasm

# Start the app in the foreground, the way the run skill walks its feature map
run:
    @echo "run: not set up. Start the dev server, the CLI on a sample input, or a library's example program, as the baseline skill's step 8 says." >&2; exit 1

# Start the app, drive the smoke rows of the run skill's feature map, stop it. check does not call it.
smoke:
    @echo "smoke: not set up. Drive the smoke rows of .claude/skills/<repo>-run/references/features.md against a fresh start and exit non-zero when one breaks, as the baseline skill's step 8 says." >&2; exit 1
