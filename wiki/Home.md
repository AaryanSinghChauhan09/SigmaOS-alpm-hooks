# SigmaOS-alpm-hooks

Arch runs executables from `/etc/pacman.d/hooks/` before and after package transactions. This crate models that mechanism: hooks declare when they run and receive transaction details on stdin.

## Overview

`SigmaOS-alpm-hooks` — Arch runs executables from `/etc/pacman.d/hooks/` before and after package transactions. This crate models that mechanism: hooks declare when they run and receive transaction details on stdin. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
