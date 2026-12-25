# Releasing

Branch names carry a prefix, listed in [CONTRIBUTING.md](CONTRIBUTING.md#branches).
`.github/workflows/label.yml` labels a new pull request from it, and
`.github/release.yml` sorts the release notes by label:

| Prefix               | Label           | Release notes section |
| -------------------- | --------------- | --------------------- |
| `feature/`           | `enhancement`   | Features              |
| `bugfix/`, `hotfix/` | `bug`           | Fixes                 |
| `docs/`              | `documentation` | Documentation         |
| `release/`           | `release`       | Left out              |
| Anything else        | None            | Other changes         |

A pull request from a fork gets no label on its own. Add it by hand before merging.

## Cutting a Release

1. On a `release/` branch, bump `version` in `[workspace.package]`, and the versions of the
   `hark` crates in `[workspace.dependencies]` to match. Run `cargo check` to update
   `Cargo.lock`, and merge it.
2. Tag the merge with the same version and push the tag:
   `git tag v0.2.0 && git push origin v0.2.0`. A tag that does not match the version
   fails the workflow before anything is built.
3. `.github/workflows/release.yml` drafts a GitHub release with an archive for each
   platform, plus a `SHA256SUMS` list:

   | Platform             | Archive                                            |
   | -------------------- | -------------------------------------------------- |
   | Linux, x86_64        | `hark-v<version>-x86_64-unknown-linux-gnu.tar.gz`  |
   | Linux, aarch64       | `hark-v<version>-aarch64-unknown-linux-gnu.tar.gz` |
   | macOS, Apple Silicon | `hark-v<version>-aarch64-apple-darwin.tar.gz`      |
   | Windows, x86_64      | `hark-v<version>-x86_64-pc-windows-msvc.zip`       |

   Each holds one folder, named like the archive, with the executable, the README and the
   license. If a build fails or is cancelled, there is no draft: choose "Re-run failed jobs"
   on the run in the Actions tab.
   Review the draft and publish it by hand. That also publishes the book, through
   `.github/workflows/book.yml`; a pre-release does not.
4. Publish the crates from a clean checkout of the tag. It needs `cargo login` once.

   ```bash
   cargo publish --workspace --dry-run    # Build every crate as it will be published
   cargo publish --workspace
   ```

   This is permanent: a version can be yanked, but not replaced or removed. If it stops
   partway, publish the crates that are left with `cargo publish -p <crate>`, in the order
   that the dry run lists them. `hark-wasm` is left out, since it is not for crates.io.
5. Approve the JavaScript package. Publishing the GitHub release starts
   `.github/workflows/npm.yml`, which submits `@hypertext-instruments/hark` to npm. On npmjs.com,
   open **Staged Packages**, check the version, and approve it with two-factor authentication. This
   is permanent too: npm never takes the same version twice.

Running `release.yml` from the Actions tab builds the same archives into a workflow
artifact without making a release.

The executables are not signed. macOS may refuse to run a downloaded one until
`xattr -d com.apple.quarantine hark`.

## Connecting npm

npm accepts the package from the workflow without a token, once the two are connected. Under
Settings → Trusted Publisher of the package on npmjs.com, choose GitHub Actions and set:

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| Organization or user | `hypertext-instruments`                                  |
| Repository           | `hark`                                                   |
| Workflow filename    | `npm.yml`                                                |
| Environment name     | `npm`                                                    |
| Allowed actions      | Neither extra one, so that a maintainer has to approve   |

Do this right before a release. npm drops a new connection that has not published anything within
two days. If it was missing or dropped, set it up again and choose "Re-run failed jobs" on the run.

The connection needs a package that exists, so the first version is published by hand, from a clean
checkout:

```bash
scripts/npm-package.sh
npm login
npm publish ./crates/hark-wasm/pkg
npm logout
```
