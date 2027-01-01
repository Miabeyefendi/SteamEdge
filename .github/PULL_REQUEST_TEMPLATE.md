<!--
Thanks for contributing. Please read CONTRIBUTING.md first.
By opening this pull request you confirm the contribution is your own work and
that you license it under AGPL-3.0-or-later.
-->

## What does this change?

<!-- One or two sentences. If it fixes an issue, write "Fixes #123". -->

## Why?

<!-- The problem behind the change. -->

## Type

- [ ] Bug fix
- [ ] New feature
- [ ] Translation
- [ ] Documentation
- [ ] Refactor / cleanup

## How was it tested?

<!--
Say what you actually ran. "cargo run, farmed for 20 minutes on two accounts,
cards still dropped" is worth more than "looks fine".
-->

- [ ] `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check` pass in `rust/` (Electron, branch `electron`: `npm run verify`, `npm run lang`, `npm test`)
- [ ] I tested the affected screen by hand
- [ ] Existing behaviour on other screens is unchanged

## Checklist

- [ ] Code follows the style of the surrounding file and is written in English (identifiers, comments, log messages); only user-facing text is Turkish
- [ ] No em dashes anywhere in code, comments, or UI strings
- [ ] New UI strings are added to all five dictionaries in `rust/ui/lang/` (`en`, `de`, `es`, `zh`, `ru`)
- [ ] Visual changes checked in both themes (VantaBlack, VantaWhite)
- [ ] A renamed stored key has its old name added to `rust/ui/key-migration.json`
- [ ] No secrets, tokens, `settings/` files, or personal Steam data included
- [ ] No new runtime dependency added without saying why below

## Screenshots

<!-- For any visual change. Before and after if you can. -->
