# Rune beta publishing

Use the Rune branch. The stable release workflow listens to version tags starting with v. Keep this channel on the separate `rune-beta` tag and explicitly mark it as a prerelease. Never replace a signed version's assets with a different build.

1. Check the version in `src-rune/Cargo.toml`, the Windows version resources and release notes. Run the locked release tests. Confirm that the Rune package jobs use the same application and dependency sources.
2. Build the Windows app with `cargo build --release --locked` from `src-rune`. Copy the release EXE to an empty staging directory. From the repository root, run `pwsh -NoProfile -File packaging/windows/sign.ps1 <staged-exe>`. Archive that signed executable with `src-rune/README.md` and `LICENSE` as `JSONinja-Rune-<version>-windows-x86_64-portable.zip`. The regular CI ZIP is unsigned.
3. Run NSIS 3.13 on `packaging/rune/windows.nsi` with `/DVERSION=<version>`, `/DSIGNED_EXE=<absolute-staged-exe>` and `/DOUTPUT=<absolute-setup-path>`. Use Windows backslashes. NSIS signs the uninstaller through the existing PowerShell signing script. Sign the resulting `JSONinja-Rune-<version>-windows-x86_64-setup.exe` with the same script. Check the certificate, timestamp and matching executable hashes. Exercise the staged files with the Windows smoke workflow.
4. Download the verified DMG and AppImage from Rune prerelease packages. Keep only the four packages in the distribution directory. With the local Tauri CLI installed and the existing signer environment configured, run `./packaging/rune/feed.ps1 -Directory <distribution-directory>` from the root. Clear the signing environment. Set `JSONINJA_RELEASE_DIR` to the absolute distribution path and run `cargo test --release --locked verify_release_assets -- --ignored --nocapture` in `src-rune`. Confirm that all four signatures verify.
5. Upload the packages, detached signatures, `rune-latest.json` and `SHA256SUMS` to the draft. Run `./packaging/rune/verify.ps1 -Directory <distribution-directory> -ReleaseId <numeric-id>` to compare every uploaded digest to the local build. Check the prerelease flag, commit and notes before publishing. Verify the public feed and confirm the stable release still serves stable clients.

Later betas replace the previous one on the live `rune-beta` release, so there is no draft. After step 4, keep a verified local copy of the old files and work in this order.

1. Upload the new packages and their signatures, then compare their digests with the local build.
2. Update the title and notes and delete the previous version's packages.
3. Run the Windows installer smoke test with `gh workflow run rune-install.yml --ref codex/rune-prototype`. It expects one version on the release.
4. Move the `rune-beta` tag to the built commit. Replace `SHA256SUMS`, then `rune-latest.json` last, because installed betas see the update as soon as the feed changes.
5. Run `verify.ps1` with the release ID and check anonymous downloads.

The Mac app has an ad hoc signature. A detached update signature does not provide Apple Developer ID or notarization. The Linux package uses a checksum-pinned AppImage tool and runtime. If an upstream continuous asset changes, review the new tool before updating the pin.
