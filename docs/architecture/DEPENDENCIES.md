# Dependencies and editions

CORE expects a sibling checkout named `core-shared`. The pinned revision lives
in the [shared checkout action](../../.github/actions/checkout-core-shared/action.yml).
Tests, native prebuilds, nightly and release workflows use that action. Compare
`git -C ../core-shared rev-parse HEAD` with its ref before reproducing a build.

For a fresh checkout with access to both repositories, install the shared
workspace first. Keep each lockfile under its own repository.

```sh
(cd ../core-shared && npm ci)
npm ci
npm run tauri dev
```

The [npm manifest](../../package.json) links components, design tokens, hooks,
icons, logging and types. Vite deduplicates Solid to preserve context across
packages. The [desktop manifest](../../src-tauri/Cargo.toml) uses the sibling
core-types crate. Change the pin in a separate dependency update and validate
the frontend and Rust workspace together.

The [workspace manifest](../../Cargo.toml) owns internal crates, profiles
and the libarchive overrides. The native bindings are checked out within CORE.
Use the existing platform setup in [the CI workflow](../../.github/workflows/tests.yml)
and [Windows guide](../../WINDOWS_BUILD.md).

Default builds use full. Rust review and acquire checks require
`--no-default-features` to exercise reduced configurations. Vite reads
`VITE_EDITION` separately. Standalone Acquire releases are maintained in
CORE-ACQ, as described in the [boundary manifest](../ACQUIRE_BOUNDARY.md).
