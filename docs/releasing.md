# Making a release

1. Write what changed at the top of `CHANGELOG.md`, for the players: `## 1.1 (2027-01-31)`, then a sentence or a list. These notes become the
   description of the release on GitHub and what Linux app managers show under "What's new".
   Until there is a version, notes stand under `## Unreleased`; that heading has to be gone before the tag.
2. Set the version in `Cargo.toml` (`1.1.0` there is `1.1` everywhere else) and run:

   ```
   cargo update --workspace
   python3 tools/release.py write
   python3 tools/release.py check
   ```
3. Commit and push that, then push the tag:

   ```
   git tag v1.1 && git push origin v1.1
   ```

`.github/workflows/release.yml` does the rest. It stops when the tag, the version and the notes do not fit together, runs the tests on Windows and
Linux, makes every package, installs each one on a system of its kind, has it change a theme in a made-up game (`packaging/smoke.sh`), and only
then publishes the release. Running the workflow by hand (**Actions**, **Release**, **Run workflow**) does all of it except publishing; the
packages are then among the run's artifacts for three days.

Fixing the notes afterwards: correct `CHANGELOG.md` and edit the description on GitHub. Running a failed release again replaces its files.

## Where the packages come from

One Linux program goes into all Linux packages. It is built on Ubuntu 22.04, so it runs on systems with glibc 2.35 or newer.

| File | Made by |
| --- | --- |
| `.exe` | `cargo build --release`; the C runtime is in it (`.cargo/config.toml`) |
| `.tar.gz`, `.deb`, `.AppImage` | `packaging/build.sh` |
| `.pkg.tar.zst`, `-aur.tar.gz` | `packaging/aur/build.sh`, from the `.tar.gz` |
| `.flatpak` | `packaging/flatpak.sh`, from the `.tar.gz` |

App managers read the entry (`.desktop`), the metainfo file and the icons in `packaging`. All carry the ID `io.github.fenris159.EDUP-Shipyard`, and
so does the code (`APP_ID`).

## The AUR and Flathub

To publish on the AUR: with an account there and its SSH key, clone `ssh://aur@aur.archlinux.org/edup-shipyard-bin.git`, copy in the
`PKGBUILD` and `.SRCINFO` from the release's `-aur.tar.gz`, commit and push. Do the same after each release.

As of December 2026 the AUR takes no new accounts, and Arch gives no date for when it will again. Until then, someone with an account can
publish it, and Arch users install the release's `.pkg.tar.zst`.

Flathub builds from source on its own servers. It would take a manifest that builds the program with the Rust extension of the SDK instead of
`packaging/io.github.fenris159.EDUP-Shipyard.yml`.
