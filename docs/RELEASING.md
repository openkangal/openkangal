# Releasing

How a release is made. The names and numbers are decided in
[ADR-0008](adr/0008-versioning.md): the last number for repairs and small features, the
middle one for a new field of work or another file format, the first one for a great
change. The tag of `0.1.1` is `v0.1.1`; one function (`kangal_core::version::display_name`) writes
the name from the Cargo version.

**Owner's say first.** Tags, pushes to `main`, merges, GitHub releases and
changes to the CI workflow are done only when the owner says so, each time.
The checklist below prepares everything up to that point.

## 1. Checks

From a clean checkout of the commit to release (see
[DEVELOPING.md](DEVELOPING.md) §1), each must pass:

```bash
cargo xtask fmt --check
```

```bash
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --all-features
```

```bash
RUSTFLAGS="-D warnings" cargo test --workspace
```

```bash
RUSTFLAGS="-D warnings" cargo test -p kangal-app --features snapshots
```

```bash
RUSTFLAGS="-D warnings" cargo build --workspace --target wasm32-unknown-unknown
```

```bash
cargo test --workspace --features kangal-kernel/slow-tests,kangal-commands/slow-tests
```

The generated documents must be current: each of these leaves `git status` clean.

```bash
UPDATE_TOOLS_MD=1 cargo test -p kangal-commands --lib tools_md
```

```bash
UPDATE_FORMAT_DOC=1 cargo test -p kangal-model --lib format
```

```bash
AGENTS_SEE=1 cargo test -p kangal-mcp --test seen_by_agents
```

```bash
WRITE_VERIFICATION=1 cargo test --release -p kangal-verify --test write_table -- --ignored
```

```bash
python tools/guide.py --check
```

```bash
python tools/third_party.py --check
```

The number of solved problems in [README.md](../README.md) is that of
[verification.md](verification.md); both are written by one command
([design/verification.md](design/verification.md#commands)), and its test
`the_table_is_that_of_the_problems` passes. `cargo deny check` passes with all four of its
parts (advisories, bans, licenses, sources), and the owner has tried the release by hand.

## 2. Version and notes

1. Set `version` in the workspace `Cargo.toml` (every crate takes it from
   there) and refresh `Cargo.lock` with `cargo check`.
2. Move the release's section in [CHANGELOG.md](../CHANGELOG.md) from
   "unreleased" to its date; list interface changes of MCP and plugins.
3. Renew [KNOWN-FAULTS.md](KNOWN-FAULTS.md): try each row in the new program, empty the part *Repaired, not yet in the
   download* into the changelog (a wrong result stays, with the version that repaired it), enter what the tests and trials found, and set the version on top.
4. If the file format number rose, `docs/format/` is regenerated and the
   changelog says so. The middle number of the version then rises too.
5. Go through [our rules](rules/updates.md#the-rules-themselves-at-every-release): does each still hold, was it kept, is a new one due? Propose what
   is found to the owner and write the line of this version.
6. Commit: `docs: release OpenKangal 0.1.1`.

## 3. Build the packages

A program holds the paths of its sources, and with them the name of the account it was built
under. They are written otherwise, in this shell for all builds below:

```bash
export RUSTFLAGS="--remap-path-prefix=$(cygpath -w ~ 2>/dev/null || echo ~)=/build"
```

```bash
cargo build --release -p kangal-app
```

This makes `openkangal` in `target/release/`. It holds both ways of starting, with the window and without (`--mcp`); `openkangal-mcp` of
`kangal-mcp` is for development and goes into no package.

The library that runs a model given out to other programs
([design/exchanged-models.md](design/exchanged-models.md#giving-out)) is built on each system there is a builder for:

```bash
cargo build --release -p kangal-given-out
```

Each goes to `given-out/<system>/` beside the program, in the package of every platform: `x86_64-windows/kangal_given_out.dll`,
`x86_64-linux/libkangal_given_out.so`, `aarch64-darwin/libkangal_given_out.dylib` and so on. The program offers just the systems that lie
there. `COPYRIGHT-library.html` of the toolchain that built them (`share/doc/rust/` in `rustc --print sysroot`) goes to
`given-out/notices/`. Nobody who knows licences has read the notice in `crates/kangal-given-out/src/notice.rs` yet; it is to be done.

The web build:

```bash
cd crates/kangal-app
```

```bash
trunk build --release
```

which writes `crates/kangal-app/dist/`.

Archive names carry the tag and the platform:

| Package | Name | Content |
|---|---|---|
| Windows x64 | `openkangal-v0.1.1-windows-x64.zip` | `openkangal.exe`, `given-out/`, `LICENSE`, `THIRD-PARTY.md`, `LICENSE-Roboto.txt`, `README.md`, `CHANGELOG.md` |
| Linux x64 | `openkangal-v0.1.1-linux-x64.tar.gz` | `openkangal`, `given-out/`, the same files |
| macOS | `openkangal-v0.1.1-macos-arm64.tar.gz` (and `-x64` when built) | the same files |
| Web | `openkangal-v0.1.1-web.zip` | the `dist/` folder, `LICENSE`, `THIRD-PARTY.md`, `LICENSE-Roboto.txt` |

`LICENSE-Roboto.txt` is in `crates/kangal-app/assets/fonts/`: the program holds the
font, whose licence (Apache 2.0) asks for its text beside every copy.

No package may hold the name of the account: `grep -ac "<name>" <file>` gives 0 for the program, the libraries and the wasm.

Binaries are not signed; the release notes say so. Make a SHA-256 sum of every
archive into `SHA256SUMS.txt` (`sha256sum openkangal-v0.1.1-* > SHA256SUMS.txt`).

Each package is built by hand on its own system; there is no release workflow. The first
public release ships Windows, Linux and Web. macOS follows.

## 4. Tag and publish (owner's go-ahead)

```bash
git tag -a v0.1.1 -m "OpenKangal 0.1.1"
```

```bash
git push origin v0.1.1
```

**First the candidate.** It uses the tag `v0.1.2-rc.1`, is marked as a pre-release and is
shown as `OpenKangal 0.1.2 (rc 1)`. It is out for at least three days, one day when it repairs weight 1,
weight 2 or a hole in security; only what it broke is repaired in that time, as `-rc.2`
([updates](rules/updates.md), rule 9). The very first release, 0.1.1, goes out without one.

Create the GitHub release for the tag with the changelog section as its notes
and the archives plus `SHA256SUMS.txt` attached. The notes also

- link the [known faults](KNOWN-FAULTS.md), renewed from the issues for this release;
- say how to go back to the version before, and whether files saved with this one open in it.

The releases before it stay as they are, with their archives and sums. The "Download" section of the README names the packages that are there.

## 5. After the release

- Copy `docs/seen-by-agents/now.txt` over `public.txt` beside it: the next version is held against it.
- Open `## 0.1.2 - unreleased` in the changelog.
- Sign the packages for the update and give the answer to the site, before the next step
  ([DEVELOPING.md](DEVELOPING.md#9-the-key-of-the-updates)).
- Enter the new version on the website, so that the programs out there tell of it.
- Close the issues whose repair is now public; no confirmed one for another reason.
- A wrong result found in a public version: its notice within two working days
  ([updates](rules/updates.md#a-wrong-result-in-a-released-version)).
- Fixes to a published release go on a branch from its tag and are released as
  the next last number (`v0.1.2`): no change of a file format.
