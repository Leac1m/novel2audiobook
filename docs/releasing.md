# Releasing

A release reaches users when you **publish** its GitHub draft: installed apps then offer it as
an update (ADR-025, architecture §15).

## Once: the signing key

Updates are signed with a private key. The public half is `plugins.updater.pubkey` in
`apps/desktop/src-tauri/tauri.conf.json`; the private half must never be committed.

1. Back up the private key file somewhere safe, such as a password manager. **If it is lost,
   installed copies can never update again** and everyone has to reinstall by hand.
2. Store it for CI: `gh secret set TAURI_SIGNING_PRIVATE_KEY < path/to/novel2audiobook.key`

The key has no password. To replace it, first ship a release signed with the old key that
contains the new public key.

## Each release

1. Set `version` under `[workspace.package]` in `Cargo.toml`, then run `cargo check` so
   `Cargo.lock` follows.
2. In `CHANGELOG.md`, rename `## Unreleased` to `## X.Y.Z`. This text is what users see.
3. Run `pnpm check`, commit, and push.
4. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`. CI stops early if the tag, the
   version and the changelog do not agree.
5. CI makes a **draft** release with the installers, their `.sig` files and `latest.json`.
   Install one and try it.
6. Publish the draft. Check it with `n2a update check` from the previous version.

Do not rename or replace files in a release: `latest.json` holds their addresses and signatures.
A tag with a hyphen (`v0.3.0-beta.1`) becomes a pre-release, which installed apps never see.

## Trying an update before publishing

Assets of a draft are not public, so serve a copy: put a signed package and a `latest.json` whose
`url` points at `http://127.0.0.1:PORT/…` in a folder, run `python3 -m http.server PORT`, and
start the installed older version with `N2A_UPDATE_URL=http://127.0.0.1:PORT/latest.json`.

## If a release is bad

Delete it or mark it as a pre-release: apps that have not updated stop seeing it. Copies that
already updated do not go back by themselves, so publish a fixed, higher version.
