# Installation

Croc ships as one `croc` binary. The TUI, workflow runtime, detached supervisor, headless interface, and provider adapters are modes of the same installation.

## Platforms

Linux x86-64/ARM64 and macOS Apple Silicon/Intel are supported. Windows uses WSL2 initially. Git 2.35 or newer is required for reliable worktrees. Source builds use a current stable Rust toolchain.

## Release install

```console
curl -fsSL https://croc.build/install.sh | sh
```

The installer downloads the matching release, verifies its published checksum, installs under `~/.local/bin`, and does not start background work automatically. Managed environments can download and verify release assets manually.

## Source install

```console
git clone https://github.com/croc-build/croc.git
cd croc
cargo build --release --workspace
install -m 0755 target/release/croc ~/.local/bin/croc
```

Release notes identify the synchronized permanent-upstream revision.

## Guided setup

```console
croc setup
```

Setup selects storage, foreground exit behavior, provider authentication, default profiles, optional detached supervisor, Herdr, and browser/computer-use support.

## Verify

```console
croc doctor
croc doctor providers
croc doctor resources
```

`doctor` checks provider authentication, project paths, job storage, worktrees, control socket, resource pools, and optional integrations.

## Storage

```text
~/.config/croc/                 configuration and registry
~/.local/share/croc/jobs/       durable jobs and artifacts
~/.local/share/croc/worktrees/  isolated writer worktrees
~/.local/state/croc/            logs, sockets, observer state
```

Existing upstream users should read [Migrating from upstream](../migration-from-upstream.md).

Next: [Choose a provider](choose-a-provider.md) and [Quickstart](quickstart.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
