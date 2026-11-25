---
name: testing-housecat-desktop
description: How to launch and validate the HouseCat desktop app (housecat-slint) end-to-end, including on a headless Linux box, using the journey self-test.
---

# Testing the HouseCat desktop app

The desktop app is `crates/housecat-slint`, its own cargo workspace on
jethaForge's Slint shell. Its self-test drives the real window through every
journey by keyboard, so prefer it over hand-driven checks.

```bash
cargo build --release --manifest-path crates/housecat-slint/Cargo.toml
housecat-slint --selftest <an empty folder>            # every journey
housecat-slint --selftest <an empty folder> H-02 H-17  # some journeys
```

- Always give it an **empty, throwaway folder**. It refuses the real user data
  directory; never point a development build at real data.
- On headless Linux, run it under `xvfb-run -a`. It needs
  `libfontconfig1-dev libxkbcommon-dev pkg-config`.
- Each step is named by its journey ID (`H-..`); a failure prints the step and
  what it saw. Steps live in `crates/housecat-slint/src/selftest.rs`.
- `--open characters` or `--open form:<action id>` starts the app on one screen,
  which is what the IME and screen-reader checks in `checks/` use.

The CLI and MCP server are tested with `cargo test --workspace` from the root;
both are generated from the action registry in
`crates/housecat-core/src/services/actions/`.
