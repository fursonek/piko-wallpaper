# ADR 0002: Licensing

- Status: accepted
- Date: 2026-12-02

## Context

The project wants to stay free for users and to grow an ecosystem of wallpapers and
third-party tools. Two risks pull in different directions: closed repackaging of the
application (for example paid copies in app stores), and friction for creators who build
wallpapers, templates or tools around the format.

## Decision

- **The application is licensed under GPL-3.0-or-later.** This covers the engine, the CLI, the
  desktop UI and everything else in the repository unless stated otherwise. Derivatives must
  stay open, and the licence is compatible with GPL and LGPL components we may want to use
  (for example libmpv).
- **The wallpaper format specification (`spec/`), the creator SDK (`packages/sdk/`, planned) and the
  example wallpapers (`examples/`) are licensed under MIT OR Apache-2.0.** Wallpapers and tools
  that implement or build on the format carry no copyleft obligations. The licence texts live
  in `spec/LICENSE-MIT` and `spec/LICENSE-APACHE`.
- **Wallpaper content is licensed by its author**, declared in the manifest's `license` field
  (SPDX expression). The online gallery will require it.
- Dependencies must use licences compatible with GPL-3.0-or-later; `cargo deny` enforces this
  in CI.
- No CLA and no DCO: contributions are accepted under the licence of the files they change.

## Alternatives considered

- **MIT/Apache-2.0 for everything:** easier adoption, but no protection against closed forks.
- **GPL for everything, including the spec and SDK:** would discourage creators and tool
  authors, which is the opposite of what an open format needs.

## Consequences

- Copying code from the application into the SDK or examples requires the author's
  permission to relicense it.
- Without a CLA, relicensing the application later would need the consent of every
  contributor; this is accepted.
