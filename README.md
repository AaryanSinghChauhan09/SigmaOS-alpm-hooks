# SigmaOS-alpm-hooks

Arch runs executables from `/etc/pacman.d/hooks/` before and after package transactions. This crate models that mechanism: hooks declare when they run and receive transaction details on stdin.

- **Category:** Package Management
- **Engine:** package_manager
- **Language:** Rust

## Build & Test

```sh
cargo build
cargo test
```

Part of the SigmaOS multi-repository component ecosystem.
