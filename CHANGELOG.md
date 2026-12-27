# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.12.0] - 2026-12-28

### Added
- bhc builds get the version macros that cabal gives GHC. hx passes
  `-DVERSION_<pkg>` and `-DMIN_VERSION_<pkg>(a,b,c)` for every package in the
  build plan that bhc does not provide itself, and each dependency's
  `cpp-options`, to dependencies and the project alike. Without them
  `#if MIN_VERSION_exceptions(0,10,6)` read the undefined macro as 0 and
  selected the code for old releases. Needs bhc 0.2.35 or later.
- `stm` is a package bhc provides. bhc 0.2.33 and later bundle their own stm
  library, and the Hackage package cannot build with bhc, so hx no longer
  fetches and builds it for a bhc build.

### Fixed
- `hx lock` no longer writes a lockfile whose versions do not go together.
  When a version conflicted with one selected earlier, the resolver undid
  its latest choice, whichever package that was, and dropped the requirement
  that had failed. For `pretty-simple` it locked `directory-1.3.11.1`, which
  needs `filepath >= 1.5`, beside `filepath-1.4.301.0`, and `hx build` failed
  in cabal's solver. The resolver now changes a choice that takes part in the
  conflict and keeps every requirement. When no versions fit together,
  `hx lock` fails and names the conflict.
- `hx build --backend bhc --native` finds the resolution `hx lock` made on a
  machine with GHC installed. It looked it up under a key without the
  versions that GHC fixes, so right after `hx lock` it said "no cached
  resolution — run `hx lock` first" and built without the dependencies.
  GHC's compiler-internal packages that such a lock includes (`rts`,
  `ghc-bignum`, `system-cxx-std-lib`) are not fetched for a bhc build: they
  are not on Hackage, and trying failed the build.
- `hx toolchain install --bhc latest` installs the newest bhc release, looked
  up on GitHub (it was fixed at 0.2.22 while 0.2.30 was current), and any
  well-formed bhc version can be installed, not only those this hx knows.
- `hx build --backend bhc --native` fails when a module of the project does
  not compile: it reported "Finished" and exited 0.
- bhc's errors are read in its own layout (`error[E0003]: ...` with the
  location on a `-->` line, or a message with numbered details), so a failed
  build says why. A dependency that failed to build was reported with no
  reason; now each failing module is named with bhc's message.
- `hx import --from cabal` reads a `.cabal` file that writes `Name:` with a
  capital, as older packages do (`split`): field names are case-insensitive.
- `hx import --from cabal` writes the `.cabal` file's `hs-source-dirs` to
  `hx.toml`; a package with its modules at the root (`colour`, `safe`)
  compiled nothing under the assumed `src`.
- bhc builds compile the modules the `.cabal` file declares and what they
  import, not every file under the source directories (`Setup.hs`, tests);
  a library-only package is no longer linked on the `--native` path; and
  GHC's boot packages that bhc does not bundle (such as `time`) are fetched
  and built instead of failing with "package not fetched".
- A locked build pins each package's flags in every scope, as it already
  pinned versions. Pinned only at the top level, a flag was chosen afresh in a
  package's custom-setup scope while the versions stayed pinned there:
  `pretty-simple` failed to build after `hx lock`, because `directory`'s
  `os-string` flag and the pinned `filepath` disagreed. Broken since 0.11.0,
  which applied `hx.lock` to `hx build`.
- `hx lock` resolves against the package instances GHC has installed. GHC
  9.14 installs `array-0.5.8.0` built against `base-4.22`, while every `array`
  release on Hackage requires `base < 4.22`, so any plan that needed `array`
  failed on 9.14 with a version conflict for `base`. Selecting the installed
  version now uses the installed instance without checking its Hackage bounds
  again, as cabal does.
  ([#83](https://github.com/arcanist-sh/hx/issues/83))
- A native build (`--native`) orders a package's modules by the imports of the
  files they `#include` as well (os-string's `Posix.hs` and `Windows.hs`
  include `Common.hs`), and ignores imports shown inside `{- ... -}` block
  comments. A Haddock example in `transformers-compat` read as the module
  importing itself, and the build failed with a dependency cycle.
- Reading a package's `.cabal` file handles internal libraries, `common`
  stanzas and executables marked `buildable: False`.
- The Nix flake builds with current nixpkgs: it gives `zstd-sys` the system
  `libzstd`, which the build looks for through pkg-config.

### Security
- Dependencies are updated for the RustSec advisories published since 0.11.0:
  `cookie` (RUSTSEC-2026-0594), `curve25519-dalek` (RUSTSEC-2026-0620; the 4.x
  copy leaves the tree with `self_update` 1.3.4), `serde_json`
  (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659), `ctutils`
  (RUSTSEC-2026-0385), `rustls-webpki` (RUSTSEC-2026-0382), `webpki-roots`
  (RUSTSEC-2026-0381) and `webpki-root-certs` (RUSTSEC-2026-0383).

### Internal
- hx is built with Rust 1.100.1; the minimum supported Rust version stays
  1.96. `notify` 9 and refreshed dependencies.

## [0.11.0] - 2026-10-20

### Added
- **`--locked` / `HX_LOCKED=1`**: `hx build`, `test`, `run`, `check` and `repl`
  fail with exit code 3 when `hx.lock` is missing or out of date, and refuse
  cached sources that do not match their pinned hashes, like `hx sync`. For CI,
  next to `hx lock --check`.
- A workflow keeps the Nix flake's inputs pinned in `flake.lock` and opens a
  weekly pull request when they change, after building the updated flake.
- Releases are submitted to winget (`raskell-io.hx`) automatically by a new
  `winget.yml` workflow, which can also be run by hand for an existing tag.

### Changed
- **`hx build`, `test`, `run`, `check` and `repl` build with the plan pinned in
  `hx.lock`** (index state, versions and flags) whenever it is current, so they
  build what `hx sync` and `hx lock --check` describe. When the lockfile no
  longer matches the project they say what changed, suggest `hx lock`, and let
  cabal plan as before.

### Fixed
- `hx sync` (and now every locked build) runs `cabal update` first when
  cabal's own Hackage index is older than the index state `hx.lock` pins,
  instead of failing with Cabal-7159 after `hx lock` refreshed only hx's index.

## [0.10.1] - 2026-10-19

### Fixed
- **`hx build --backend bhc` builds library-only packages.** A package
  without an `executable` stanza is now compiled and type-checked with BHC
  (`-c`, objects and interfaces under `.hx/bhc-build/`) instead of being
  linked as a program, which failed for want of a `main`. Executables link
  as before. ([#61](https://github.com/arcanist-sh/hx/issues/61))

## [0.10.0] - 2026-10-19

### Added
- **`hx install` and `hx uninstall`**, the `cargo install` of Haskell: build a
  package's executables from Hackage (`hx install hlint`,
  `hx install fourmolu@0.18.0`), a git repository (`--git <url> [--rev]`) or a
  local project (`--path`), with the active GHC or `--ghc`, and place them in
  `~/.hx/bin`. Installs are recorded in `~/.hx/installed.toml`;
  `hx install --list` shows them, reinstalling an up-to-date version is a
  no-op (`--force` rebuilds), and executables owned by another package are
  never overwritten silently.
- **Workspaces.** `hx workspace init|add|rm|list|affected` manage
  multi-package projects, with `cabal.project` as the single member list.
  `hx build`/`test`/`check`/`run` work across all members at the root and on
  the current member from inside one, sharing the root lockfile and toolchain;
  `-p/--package` is repeatable, and `--changed [BASE]` acts only on members
  touched since `BASE` and the members that depend on them.
- **Release metadata from ghcup.** hx reads GHC, Cabal and HLS releases,
  recommendations, download URLs and checksums from ghcup's published
  metadata (cached for a day, with hx's built-in tables as the offline
  fallback), so new releases and renamed downloads reach hx without an hx
  update. On Linux it picks the build for your distribution, including
  Alpine/musl. `hx toolchain list` marks installed, recommended and latest
  GHC and Cabal versions (`--available` lists all), and `hx doctor` mentions
  when a newer recommended release exists.
- **Reproducible, verifiable lockfiles.** `hx.lock` format 2 pins every
  dependency by the SHA-256 of its source tarball and its Hackage `.cabal`
  revision, together with the index state, compiler and platform it was
  resolved for. `hx fetch` downloads and verifies every locked source,
  `hx sync --offline` builds without network access, and `hx lock --check`
  verifies the lockfile for CI. Existing lockfiles keep working and upgrade on
  the next `hx lock`.
- **`hx test` with BHC** builds and runs the project's test suites with BHC,
  reporting results per suite; `--package` selects a member or a suite and
  `--pattern` is forwarded to hspec or tasty.
- **Package registries.** `hx publish --registry <name|url>`,
  `hx search --registry` and `hx registry login|logout|list|add|info|yank|owner|token`.
  The [arcanist.sh registry](https://arcanist.sh/registry/) is built in as
  `arcanist`, and `hx registry add` writes the signed (hackage-security)
  `repository` stanza so plain cabal builds use it too. Hackage stays the
  default.
- **Every location in one place.** `hx config path --all` lists where hx
  keeps config, plugins, caches, the Cabal store and toolchains, and which
  setting chose each; `hx cache status` shows cache locations.
- Environment variables: `HX_OFFLINE`, `HX_GHCUP_METADATA_URL`,
  `HX_HACKAGE_URL`, `HX_REGISTRY_TOKEN`, `HX_BHC_PLATFORM_URL`, and the now
  honoured `HX_CACHE_DIR`, `HX_STORE_DIR`, `HX_HOME` and `--config-file`.

### Changed
- **`hx sync` builds with exactly what `hx.lock` records** (versions, flags,
  index state) and refuses source tarballs whose hash does not match.
- `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` apply to every hx location on every
  platform. Default locations are unchanged.
- HTTPS trusts the operating system's certificate store in addition to the
  bundled Mozilla roots, honours `HTTPS_PROXY`/`HTTP_PROXY`/`NO_PROXY` and
  system proxy settings, and identifies as `hx/<version>`.
- Linux release binaries link against glibc 2.28 (Debian 10, Ubuntu 20.04,
  RHEL 8 and later); `install.sh` installs the static musl build on x86_64
  Linux, and `hx upgrade` stays on the variant it was installed as.
- Dependency updates: reqwest 0.13, sha2 0.11, directories 6, criterion 0.8;
  `dirs` and `dirs-next` are no longer used.

### Fixed
- `hx search` on macOS finds the index mirrored by `hx index update`.
- Native GHC and BHC builds find the package databases hx writes, on every
  platform and with `XDG_CACHE_HOME` set.
- `hx lock --cabal` passes `--store-dir` where cabal expects it.
- Multi-line `depends:` entries from `ghc-pkg` are read in full.
- `hx test --package <name>` passes a valid Cabal target; workspace test runs
  skip members without test suites; a partial build no longer marks the whole
  workspace up to date; `hx sync` builds every workspace member.
- `cabal.project` parsing supports globs, `.cabal` paths, comma-separated
  lists and `optional-packages`.

### Internal
- CI reads the Rust toolchain from `rust-toolchain.toml` everywhere, builds
  all six release targets and the Nix flake on pull requests that can affect
  them, audits dependencies on every change and weekly, and Dependabot
  proposes Cargo updates. Nightly real-world builds cover GHC 9.10, 9.12 and
  9.14 and run the BHC pipeline on BHC 0.2.22.
- One shared HTTP client (`hx_core::http`) and one hashing helper
  (`hx_core::hash`); golden tests pin every cache key and checksum.

## [0.9.3] - 2026-10-19

### Added
- **GHC 9.12 and 9.14, Cabal 3.14–3.18 and BHC up to 0.2.22** are known
  versions, installable with `hx toolchain install`.
- **`hx toolchain install --cabal` downloads Cabal directly**, falling back to
  ghcup only when needed, the same way GHC installs work. `--ghcup` still
  forces ghcup.
- **Per-release HLS compatibility.** `hx doctor` and `hx ide status` check the
  installed HLS against the upstream support table for the exact GHC release,
  and recommend the last HLS that supports an older GHC.

### Changed
- **Recommended toolchain: GHC 9.10.3, Cabal 3.16.1.0, HLS 2.14.0.0**, matching
  ghcup's recommendations (GHC 9.10.3 is also the compiler of Stackage LTS 24).
  BHC's recommended version is 0.2.22.
- **Direct GHC installs on Linux use the distribution builds GHC publishes**
  (the deb10 build, glibc 2.28, available on x86_64 and aarch64 for every
  release from 9.2.8 to 9.14.1), and locate the unpacked bindist directory for
  both the 9.2 and the 9.4+ layouts.
- **Cabal downloads follow the 3.18 release naming** (`x86_64-linux-unknown`,
  `aarch64-apple-darwin`, `x86_64-mingw64`) and keep the earlier naming for
  older releases.
- **Stackage snapshots are read in full**, including the compiler from
  `with-compiler:`; snapshot-to-GHC defaults cover LTS 23, LTS 24 and current
  nightlies, and `hx import --from stack` shares that table.
- **Templates and `hx init` accept `base` up to 4.22**, so new projects target
  GHC 9.6 through 9.14.
- `hx nix` falls back to the recommended GHC when a project pins none.
- Links in generated files point at `bhc.arcanist.sh` and
  `arcanist.sh/hx/install.sh`.
- **The BHC Platform snapshot registry is served from
  `arcanist.sh/bhc-platform/`**; `HX_BHC_PLATFORM_URL` selects a mirror.
  Embedded snapshots keep working offline.
- `hx doctor` suggests a newer BHC Platform only when a released BHC can use
  it, and names that release in the fix command.
- **The solver's index and resolution caches use postcard**, a maintained
  format. Existing caches are rebuilt automatically on first use; the full
  Hackage index (19,461 packages, 153,513 versions) loads from cache in
  about 0.1 s.
- Dependency updates: `toml` 1, `indicatif` 0.18, `console` 0.16, `notify` 8,
  `notify-debouncer-mini` 0.7, `which` 8, `anstream` 1, `ed25519-dalek` 3,
  `steel-core` 0.8, `zip` 9, `self_update` 1.3.

### Security
- All RustSec advisories against hx's dependency tree are resolved: patched
  `rustls` (0.23.46) and `quinn-proto`, `zip` 9, and `self_update` 1.3, which
  removes `quick-xml` from the tree. `cargo audit` reports no vulnerabilities.
- `atty` is replaced by `std::io::IsTerminal`.
- TLS stays on pure-Rust `ring` across all release targets: `self_update` uses
  its ureq backend, so no C crypto library is pulled into the cross builds.

### Internal
- Builds with Rust 1.99.1 (`rust-toolchain.toml`, `mise.toml`, workflows); the
  MSRV stays 1.96. `async-trait` 0.1.92 is required for 1.99's clippy.
- New tests cover Cabal zip extraction (including path-traversal rejection),
  the `hx upgrade` archive path, real-world Stackage `cabal.config` parsing,
  and the solver cache encoding.
- A nightly `toolchain-direct` job installs GHC and Cabal with hx on a Linux
  runner with ghcup removed from `PATH`.

## [0.9.2] - 2026-09-04

### Changed
- **The binary name is no longer fixed to `hx`.** The Helix editor's binary is
  also called `hx` and ships in most distributions, so a machine can end up with
  two executables under one name — whichever comes first on `PATH` wins and the
  other becomes unreachable. hx now adapts instead of colliding.
  - The CLI derives its command name from `argv[0]`, so help text, usage,
    parse errors, completions and man pages all follow the name the binary was
    actually installed under. Previously these were hardcoded: a renamed binary
    printed `hx` throughout its help and, worse, generated shell completions
    registered against `hx` — a command absent from that machine.
    ([#19](https://github.com/arcanist-sh/hx/pull/19))
  - `install.sh` probes `PATH` and installs as **`hxs`** when something else
    already owns `hx`, reporting it plainly. It distinguishes an upgrade from a
    collision: an hx installed elsewhere keeps the name rather than being
    silently renamed. `HX_BINARY_NAME` or `--binary-name` overrides in either
    direction. ([#22](https://github.com/arcanist-sh/hx/pull/22))
  - **Breaking for Homebrew tap users.** The generated formula now installs the
    binary as `hxs`, so `brew upgrade` replaces an existing `hx` with `hxs`.
    Homebrew removed formula options, so a formula cannot detect and adapt the
    way `install.sh` does — one name has to serve every brew user. Renaming was
    chosen over `conflicts_with "helix"` because a Haskell toolchain is not an
    alternative to an editor and someone may reasonably want both. The formula's
    caveats explain how to symlink the short name back.
    ([#25](https://github.com/arcanist-sh/hx/pull/25))
  - ([#17](https://github.com/arcanist-sh/hx/issues/17))

### Added
- **`hx doctor` reports binary name collisions.** It warns in both directions —
  when another `hx` shadows this one, and when this one shadows another, since
  installing hx ahead of Helix silently breaks that editor. This covers the case
  install-time detection cannot: installing hx first and Helix second. Stays
  quiet when hx was not reached through `PATH` at all.
  ([#21](https://github.com/arcanist-sh/hx/pull/21))

### Fixed
- **Documented cache and config directory paths were wrong on macOS and
  Windows.** `ProjectDirs` does not place the project at the top of the platform
  directory: macOS joins the parts into a bundle id and Windows joins
  organization and application. The real locations are
  `~/Library/Caches/io.raskell.hx` and `%LOCALAPPDATA%\raskell\hx\cache`, not
  `~/Library/Caches/hx` and `%LOCALAPPDATA%\hx\cache`. `cabal_store_dir()` was
  also documented as `~/.hx/store` throughout but returns
  `<global cache>/cabal/store`. These are the paths users follow to find or
  clear their own cache, and on those platforms they did not exist.
  ([#23](https://github.com/arcanist-sh/hx/pull/23))
- **`hx upgrade` and `install.sh` targeted the pre-rename GitHub org.** Both
  resolved `raskell-io/hx` and worked only by following a redirect; they now
  name `arcanist-sh/hx` directly. The generated Homebrew formula and install
  script did too, which meant regenerating the published tap formula would have
  silently reverted a hand-applied fix. Project templates also wrote a
  `raskell-io` link into every generated `hx.toml`.
  ([#26](https://github.com/arcanist-sh/hx/pull/26),
  [#27](https://github.com/arcanist-sh/hx/pull/27))
- **The generated Homebrew formula could not install.** It referenced
  `completions/*` files that the release archive does not contain — it ships only
  the binary. Completions are now generated from the installed binary, which also
  makes them correct for a renamed install.
  ([#25](https://github.com/arcanist-sh/hx/pull/25))

### Internal
- CI passes `--locked`, so a manifest declaring a dependency the lockfile lacks
  fails the build instead of silently regenerating `Cargo.lock` and going green.
  ([#24](https://github.com/arcanist-sh/hx/pull/24))
- **The Nix flake builds from source.** It previously fetched prebuilt release
  tarballs pinned to a version and per-platform sha256, so it went stale after
  every release — it had drifted to v0.4.1 while releases reached v0.9.x.
  `rustPlatform.buildRustPackage` now reads the version from `Cargo.toml` and
  vendors dependencies from the committed `Cargo.lock`, so it always matches the
  checked-out revision. ([#16](https://github.com/arcanist-sh/hx/pull/16))
- **FlakeHub and Docker release publishing repaired.** Both failed on the v0.9.1
  tag for reasons unrelated to that release's contents: `nix flake show
  --all-systems` could not evaluate after nixpkgs 26.11 dropped x86_64-darwin
  while the flake still declared it. Supported systems are now enumerated
  explicitly. The prebuilt x86_64-darwin binary is still shipped as a release
  artifact; only the Nix package dropped that platform.
  ([#15](https://github.com/arcanist-sh/hx/pull/15))

## [0.9.1] - 2026-08-01

### Fixed
- **Live build progress for `hx build`, `hx run`, and `hx test`.** Cabal's output
  is now streamed as it is produced instead of being buffered until the build
  finishes (which left only a spinner for the whole compile). In the default
  compact mode the spinner now reflects live progress (`Compiling Data.Foo
  (3/10)`, `Linking …`), parsed from GHC/cabal output; with `--verbose` the
  underlying tool output streams line-by-line rather than being dumped at the
  end. `hx run` inherits the terminal's stdio, so build progress and the
  program's own output stream live and interactive programs can read from stdin.
  ([#6](https://github.com/arcanist-sh/hx/issues/6))
  - New `CommandRunner::run_streaming` (captures full output while invoking a
    per-line callback as lines arrive) and `CommandRunner::run_inherited`
    (stdio passthrough) in `hx-core`.
- **No more stack overflow on Windows.** The CLI now runs on a dedicated
  16 MB-stack thread, and the MCP server builds its tool definitions one tool at
  a time, fixing stack overflows observed on Windows. The MCP server also exits
  cleanly on stdin EOF.

### Documentation
- BHC native exit codes are now documented as faithful, following the merge of
  the BHC-side fix.

### CI
- Bump `actions/checkout` from v5 to v7; green Lint (fmt + clippy) and Windows
  tests.

## [0.9.0] - 2026-06-29

### Added
- **BHC backend native builds — dependencies, run, and test.** `hx build/run/test
  --backend bhc --native` now compile a project *and its dependencies* from
  source into a BHC package database and build/run/test against it, instead of
  only handling base-only projects.
  - `hx build --backend bhc --native` resolves the dependency set, fetches it,
    builds each package in topological order into a package database (each
    compiled against the packages already built), and links the project against
    it. It falls back to a local-only build when there are no dependencies, no
    cached resolution, or fetching fails, so offline builds keep working.
  - `hx run --backend bhc --native` builds the native executable and runs it,
    forwarding program arguments — the path required to run code that calls into
    dependencies (the interpreter only has interface information for imports).
  - `hx test --backend bhc --native` compiles a conventional test entry point
    (`test/Main.hs`, `test/Spec.hs`, `tests/Main.hs`, `tests/Spec.hs`) to a
    native executable and runs it; a zero exit status is a pass.
- **`--package-id` is honored for BHC.** hx now passes BHC's `--package-id` flag
  (double dash, matching its other flags), so a selected package's exposed
  modules and its transitive `depends:` closure are visible during compilation.
- **BHC REPL launches correctly.** `hx repl --backend bhc` invokes `bhc repl`
  with BHC's flag spellings (`--profile`, `--import-path`, `--package-db`),
  forwarding the project's package database and source directories.

### Fixed
- **Interfaces are installed into the package database.** Built BHC packages now
  copy their `.bhi` interfaces into the directory the registration file's
  `import-dirs` points at, so consumers can resolve imports against them.
- **Cached packages are registered on a warm cache.** A native build no longer
  skips registration on an artifact-cache hit, which previously left the package
  database empty and broke the second (cached) build.
- **Artifact retrieval creates its destination directory**, so a valid cache hit
  on a clean tree is no longer lost to a full rebuild.
- **The main module is compiled by file, not name.** The BHC native build
  resolves the main module to its source file (`Main` → `src/Main.hs`) rather
  than passing the module name to BHC, which compiles a file.

### Documentation
- New `docs/BHC_NATIVE_BUILD.md` covering BHC separate compilation, package
  databases (flat and registered `.conf` layouts), the
  `--package-db`/`--package-id`/`--package-dir`/`--import-path` flags, package
  visibility scoping, and the native build/run/test workflow.

## [0.8.2] - 2026-06-23

### Added
- **`hx build --native` builds external dependencies from source.** Previously the
  native build path only worked for base-only projects; any external Hackage
  dependency fell back to cabal. It now fetches a project's dependencies, compiles
  them from source, registers them in a native package store, and links the local
  project against them — without cabal. Transitive source chains work too
  (validated on `primitive → vector-stream → vector`). The feature is experimental
  and always falls back to cabal when a dependency cannot be built natively, so the
  result is never partial or incorrect.

### Performance
- **GHC configuration detection is cached on disk.** Each native build re-ran
  `ghc`/`ghc-pkg` introspection (~150 ms) whose result is fixed for a given GHC
  install. It is now memoised in the native store (keyed by GHC path and version),
  dropping detection to ~1 ms. A steady-state native rebuild of a project with an
  external dependency now edges out the equivalent cabal rebuild (~0.36 s vs
  ~0.38 s) instead of trailing it. The base-only native speedup is unchanged.

### Fixed
- **Conditional `c-sources` parsing.** The flat `.cabal` parser folded conditional
  lines (`if os(windows)`, `else`, `{`, `}`) into the preceding field, polluting
  list fields like `c-sources` with tokens such as `if` and `!os(solaris)` that were
  then passed to the C compiler as bogus source files. Conditional and brace lines
  are now treated as field terminators.
- **Native dependency builds:** compile modules in topological order; expose boot
  packages by name rather than a fabricated `-package-id`; stamp dependency
  interfaces with `-this-unit-id`; pass the native store package db and dependency
  ids to the link step; make `ghc-pkg register` idempotent and reuse already-built
  dependency archives; add GHC's RTS include dirs so C sources can `#include
  <HsFFI.h>`; drop architecture-incompatible C flags (e.g. `-msse2` on arm64);
  restrict a dependency's compiled modules to its declared library modules so stray
  `test/` or `benchmarks/` modules are not built; and put the native store db on the
  dependency compile path so packages that depend on other source-built packages
  resolve.

## [0.8.1] - 2026-06-21

### Performance
- **Faster cold dependency resolution.** Conditional evaluation (0.7.14) had added ~32% to the first `hx lock` after the Hackage index changes, because the parser allocated a lowercased copy of every line across the full ~90 MB index and ran a flag pre-scan on every package. The cold index parse drops from ~5.5 s back to ~4.9 s (a non-allocating case-insensitive keyword check, plus skipping the flag scan when a package declares no flags). Behavior is unchanged; a warm lock remains ~37 ms.

## [0.8.0] - 2026-06-21

A milestone release consolidating the correctness work of the 0.7.11–0.7.16
series. No new code beyond 0.7.16 — 0.8.0 marks the point at which hx adopts,
locks, and builds real Haskell projects of every common shape, and is honest
when it cannot. Highlights from the series:

- **Adopt existing projects.** `hx import --from cabal` works on a bare `.cabal`
  with no `cabal.project` (single-package), and `hx import --from stack` on Stack
  projects; "project not found" now suggests the adoption command (0.7.13).
- **Lockfiles that mean something.** Single-package projects get a real, populated
  lockfile so `hx why`/`hx deps`/`hx outdated` work (0.7.11); the native solver
  evaluates `.cabal` conditionals (`os`/`arch`/`impl(ghc)`/`flag`) and excludes
  disabled-component (`buildable: False`) dependencies, so platform/compiler-specific
  packages no longer leak (0.7.14–0.7.15); the constraint parser handles wildcards,
  set-version, and parenthesised forms (0.7.11).
- **Every project shape builds.** Multi-package workspaces build/test all members
  via the `all` target (`--package` to narrow), and `build-type: Custom` packages
  build through cabal delegation (0.7.16).
- **BHC, driven correctly.** The BHC backend uses the shipped compiler's real CLI,
  wires `LIBRARY_PATH`, and reports failure from output since BHC can exit zero on
  errors; `hx toolchain install --bhc` fetches and verifies real releases (0.7.12).

See the 0.7.11–0.7.16 entries below for full detail.

## [0.7.16] - 2026-06-21

### Fixed
- **`hx build` and `hx test` now work in a multi-package workspace.** A `cabal.project` with several local packages has no package in the root directory, so hx's untargeted `cabal build` / `cabal test` failed with `Cabal-7134: No targets given`. hx now builds and tests every member via the `all` target unless a specific `--package` is requested. Verified by adopting a real 6-package workspace (the `prettyprinter` repo) — all members build and the test suites pass — and `build-type: Custom` packages (custom `Setup.hs`) already build correctly through the cabal delegation.

### Added
- The real-world build job now covers a multi-package workspace (a `cabal.project` with a library plus an app that depends on it), exercising the `all`-target build and test path.

## [0.7.15] - 2026-06-21

### Fixed
- **Dependencies of disabled components (`buildable: False`) no longer enter the lockfile.** Many packages gate an executable or test-suite with `if flag(x) buildable: True else buildable: False` while declaring its `build-depends` unconditionally. The solver now tracks each component's effective `buildable` state and drops its dependencies when it is disabled. Adopting `pretty-simple` (whose example/JSON executables default off) drops the lockfile from 57 packages to 23 — `aeson`, pulled in only by the disabled JSON example, is gone — and the build still succeeds.

### Added
- The real-world build job now also adopts a multi-component package (`pretty-simple`: library + executables + test-suite + benchmark, with component-gating flags), asserting that a disabled component's dependency does not leak into the lockfile.

## [0.7.14] - 2026-06-21

### Fixed
- **The native solver now evaluates `.cabal` conditionals, so platform- and compiler-specific dependencies no longer leak into the lockfile.** Previously every `if`/`elif`/`else` branch was collected unconditionally — adopting `optparse-applicative` on macOS + GHC 9.8 put `Win32` (Windows-only, via `process`'s `if os(windows)`) and `semigroups` (`if !impl(ghc >= 8)`) into the lockfile, neither of which applies. The parser now understands `if`/`elif`/`else` nesting and evaluates `os(…)`, `arch(…)`, `impl(ghc …)`, and `flag(…)` (using the package's own flag defaults) against the target GHC and host platform. For that project the lockfile drops from 36 packages to 22, and the build and test suite still pass. The Hackage index cache is keyed by build context so a different GHC/platform reparses correctly rather than reusing a mismatched graph.

## [0.7.13] - 2026-06-21

### Fixed
- **Adopting an existing Cabal project no longer requires a `cabal.project`.** `hx import --from cabal` now treats a lone `.cabal` file as a single-package project and generates `hx.toml` from it — the common layout for single-package libraries. Previously it failed with `cabal.project not found`, even though `lock`/`build` work fine without one.
- **"project not found" now tells you how to adopt.** Running `hx build` (or any project command) in an existing Cabal or Stack project that has no `hx.toml` previously dead-ended with a bare `project not found`. It now detects the project and suggests the adoption command — `hx import --from cabal` or `hx import --from stack` — alongside `hx init`. Structured hx errors are also rendered with their fixes generally, instead of falling through to a bare debug line.

### Added
- The real-world build job now includes an end-to-end adoption scenario: it fetches a real published library from Hackage (`optparse-applicative`), adopts it with `hx import`, and locks, builds, and tests it — validating hx against a project it did not generate.

## [0.7.12] - 2026-06-21

### Fixed
- **The BHC backend now drives BHC correctly end to end.** `hx build` against a `bhc`-backed project was generating a command line the shipped BHC (0.2.3) rejects. Fixed across the board, validated against a real BHC toolchain:
  - **Invocation form.** hx invoked `bhc build --profile=… --tensor-fusion --emit-kernel-report`, but BHC's `build` subcommand is a stub and those flags don't exist. hx now enumerates the project's `.hs` sources and invokes the working top-level form — `bhc --profile <p> -O <n> -I <dir> <files…> -o <out>` — with global options preceding the files. `--tensor-fusion` is dropped (it is implied by `--profile numeric`) and the kernel report uses BHC's actual `--kernel-report`.
  - **Runtime linking.** BHC references `-lbhc_rts` without adding a library search path, so hx now sets `LIBRARY_PATH` to BHC's `lib/` directory (discovered next to the binary); previously every link failed with `library 'bhc_rts' not found`.
  - **Honest failure reporting.** BHC 0.2.3 frequently exits 0 while printing compile/link errors; `hx build` now also inspects the output, so a failed BHC build reports failure (non-zero exit) instead of a false success.
- **`hx toolchain install --bhc` works against the real BHC releases.** The download pointed at a non-existent repo (`bhc-lang/bhc`) with a versioned filename. It now fetches `bhc-<platform>.tar.gz` from `arcanist-sh/bhc`, verifies it against the release `SHA256SUMS.txt` (manifest matched on basename), preserves BHC's flat `bhc` + sibling `lib/` layout on extraction, and activates a version by symlinking both the binary and its `lib/` so the runtime is found. Known versions updated through 0.2.3.

### Added
- **BHC pipeline smoke test** (`scripts/bhc-smoke.sh`) and a `bhc-pipeline` CI job (in `real-world.yml`) that installs a real BHC toolchain and builds + runs a BHC project through hx, asserting both a successful build and that a broken build is reported as a failure. The `server`/`numeric` templates remain gated in the main matrix — BHC 0.2.3 cannot yet compile their source (polymorphic numerics, Servant).

## [0.7.11] - 2026-06-20

### Fixed
- **`hx lock` now produces a real lockfile for single-package projects (and `hx why` / `hx deps` work as a result).** Previously the native solver wrote `packages = []` for every `hx new`/`hx init` project — silently, so `build` still worked but `why`/`deps`/`outdated` read an empty lockfile. Several layered bugs, all found by the new daily-driver command coverage:
  - **Dependency collection** only scanned workspace members, so single-package projects contributed no dependencies. It now reads the project's own `.cabal` too.
  - **GHC-bundled packages** (rts, base, ghc-prim, template-haskell, …) were being resolved from Hackage, which failed (`package not found: rts`) or chased false cycles. They are now treated as toolchain-provided; reinstallable boot packages (containers, text, …) still resolve from Hackage.
  - **Cycle detection** used a flat selection log as if it were a DFS path, so any diamond dependency was misreported as a cycle (`array -> text -> array`). Removed; real cycles are absorbed by the already-selected check.
  - **Unresolvable transitive deps** from `.cabal` conditionals this parser doesn't evaluate (e.g. the `unbuildable` sentinel) now skip instead of aborting the whole lock.
- **Cabal version-constraint parsing no longer mangles real Hackage `.cabal` files.** Surfaced via `hx outdated`/`hx lock`:
  - Wildcard constraints (`== 0.5.*`, `== 1.0.* || == 1.2.*`) were rejected and silently downgraded to *unconstrained*. They now desugar to `>= A.B && < A.(B+1)`.
  - Set-version notation (`base ^>= {4.14, 4.17}`) split on the comma *inside* the braces, producing a phantom dependency; it now parses as `^>=4.14 || ^>=4.17`.
  - Parenthesised constraints (`base (>= 4.9 && < 5)`) parsed the name as `base (`; the name now stops at the parenthesis and grouping parens are handled.
  - Sibling fields at the same indentation as `build-depends` (`default-language:`, `hs-source-dirs:`) were appended to the dependency list (`>= 3 && < 4Hs-Source-Dirs: src`). The parser now follows Cabal's layout rule — a line continues the field only when indented strictly deeper.
  - Net effect: `hx lock`/`hx outdated` on a real project go from a flood of `Could not parse version constraint` warnings (and dropped constraints) to clean output.

### Added
- The real-world build job now exercises the daily-driver commands (`check`, `add`, `lock`, `sync`, `tree`, `outdated`, `why`, `deps`, `info`, `rm`, `clean`, `publish --dry-run`, plus `fmt`/`lint` when present) against a scaffolded project with real Hackage dependencies — asserting clean output *and* that the lockfile is actually populated and `rm` removes the dependency.
- A protocol-level e2e test for `hx mcp` (drives the real binary over stdio).

## [0.7.10] - 2026-06-19

### Fixed
- **`hx new webapp` (and the `server` template) now compile.** The Servant API needed `DataKinds`, the JSON model needed `DerivingStrategies`/`DeriveAnyClass`, and the handler passed a `String` where `Text` was expected (now `pack`ed). Enabled the extensions via `default-extensions` and fixed the conversion. Found by the widened real-world build job.

### Changed
- The real-world build job now covers the full template set (webapp, server, numeric) on its nightly run, and skips BHC-backed templates (`server`, `numeric`) with a clear note when the BHC compiler isn't installed, instead of reporting a failure.

## [0.7.9] - 2026-06-19

### Fixed
- **`hx new cli` and `hx new library` now compile.** Both templates were generated with code that failed to build: a `String`/`Text` mismatch in the CLI greeting (missing `OverloadedStrings`, bogus `toText = id`) and `deriving stock (...)` without the `DerivingStrategies` extension. Surfaced by the new real-world build job.
- **No more "Unable to create steel home directory" warning** on minimal machines: the plugin runtime now ensures the platform data directory exists before initializing Steel.

### Added
- **Real-world build CI** (`real-world.yml`, nightly + on-demand): drives `init`/`new` → build → test → run against projects with real Hackage dependencies, so broken templates and toolchain regressions are caught automatically.

## [0.7.8] - 2026-06-19

### Added
- **`hx mcp` — an MCP (Model Context Protocol) server for AI agents.** Speaks JSON-RPC 2.0 over stdio and exposes tools for build, check, test, run, lock, sync, fmt, lint, doctor, and dependency management (each shelling out to `hx`). Point an MCP client at `hx mcp`.
- **Agent-facing docs:** an `AGENTS.md` guide (exit codes, the MCP server, common workflows), a Claude Code skill at `.claude/skills/hx/SKILL.md`, and an `llms.txt` project map served at `arcanist.sh/hx/llms.txt`.

## [0.7.7] - 2026-06-19

### Performance
- **`hx clean` is ~8.6× faster.** It was spinning up the plugin (Steel) runtime on every invocation even when no clean hooks were configured, which dominated an operation that is just `rm -rf .hx`. Plugin init is now gated on configured pre/post-clean hooks: 31.9 ms → 3.7 ms (now ~4.8× faster than `cabal clean`, previously slower). With this, hx is faster than cabal on all four measured operations.

### Fixed
- `scripts/benchmark-comparison.sh` wrapped each command in single quotes before passing it to hyperfine, so every benchmark failed with exit 127. The quoting is corrected so the script runs.

## [0.7.6] - 2026-06-19

### Performance
- **No-op native rebuilds are ~24× faster.** `hx build --native` spent ~74 ms spawning `ghc`/`ghc-pkg` (toolchain + package-database resolution) on every build, even when nothing had changed. A subprocess-free up-to-date check now short-circuits no-op builds before any resolution, and an mtime+size fast path avoids re-hashing unchanged sources. Measured: 78.6 ms → 3.3 ms, making incremental rebuilds ~5.4× faster than cabal (previously slower). ([#5])

[#5]: https://github.com/arcanist-sh/hx/issues/5

## [0.7.5] - 2026-06-18

### Fixed
- **`cargo install hx-cli` works.** The language-server crate is now published to crates.io as **`hx-ls`** — the `hx-lsp` name is owned by an unrelated crate, which blocked the publish chain at its last step and left `hx-cli` unpublished. The Rust library name stays `hx_lsp`, so no source or import changes; this completes crates.io publishing for the whole workspace including `hx-cli`.

## [0.7.4] - 2026-06-18

### Fixed
- **crates.io publishing works end to end** - `hx-solver` declared its `hx-core` dependency as path-only, which crates.io rejects on publish; this failed `hx-solver` and cascaded to every crate depending on it (`hx-cabal`, `hx-bhc`, `hx-doctor`, `hx-cli`). `hx-cli` had therefore never reached crates.io and `cargo install hx-cli` never worked. `hx-solver` now inherits the dependency from the workspace, so the full crate graph — including `hx-cli` — publishes.

### Changed
- CI: the crates.io publish job no longer hides failures behind `|| true` / `continue-on-error`. It tolerates an already-published version (idempotent re-runs) but fails the job on any real publish error, and uses the `CARGO_REGISTRY_TOKEN` environment variable instead of the deprecated `--token` flag.

## [0.7.3] - 2026-06-18

### Changed
- CI: release workflow actions bumped to their Node 24 majors (`upload-artifact` v7, `download-artifact` v8, `action-gh-release` v3) to clear Node 20 deprecation warnings; added a grouped GitHub Actions Dependabot config so future runtime deprecations surface as PRs.

## [0.7.2] - 2026-06-18

### Changed
- Refreshed documentation and install links from the legacy `raskell.io` / `raskell-io` brand to the current `arcanist.sh` domains and `arcanist-sh` GitHub org (README, getting-started, benchmarks, contributing, and the crate `repository` metadata). Package-manager identifiers that are still published under the old namespace (e.g. the WinGet package) are left unchanged.

## [0.7.1] - 2026-06-18

### Added
- **`hx import --from stack` handles multi-package projects** - a `stack.yaml` listing local `packages:` now generates a `cabal.project` alongside `hx.toml` so hx recognizes the workspace members, instead of dropping them ([#2])

### Fixed
- **`hx import --from stack` respects the explicit `compiler:` field** - it now takes precedence over the resolver-derived GHC default ([#2])
- **`hx import --from stack` strips inline YAML comments** - trailing `# ...` annotations on extra-deps/resolver lines no longer leak into the imported version string ([#2])

[#2]: https://github.com/arcanist-sh/hx/issues/2

## [0.7.0] - 2026-06-17

### Changed
- **BHC build pipeline emits BHC-native flags** - `hx build` now generates BHC's actual CLI flags instead of GHC-style ones: `--hidir`/`--odir`, `--import-path <dir>`, `--package-db <path>`, `-O <n>`, `--Wall`/`--Werror`, and `.bhi` interface files
- Package database is read directly from the filesystem by scanning `.conf` files instead of shelling out to `bhc-pkg`, dropping the `which` dependency
- Pinned the Rust toolchain to 1.96.0 (`rust-toolchain.toml` + `mise.toml`) and set `rust-version = "1.96"` as the workspace MSRV
- Refreshed dependencies within semver and upgraded `clap_mangen` 0.2 → 0.3

### Added
- BHC builtin package mapping (`base`, `text`, `containers`, …) so packages provided by BHC's stdlib are skipped during compilation

## [0.6.0] - 2026-06-12

### Added
- **BHC-native build pipeline** - `hx build` drives BHC directly through its real CLI flags, with a native builder, package database handling, and per-package builds
- **BHC REPL backend** - `hx repl` works against BHC projects
- **Content-addressed artifact cache** - compiled artifacts keyed by SHA-256 of source, compiler version, flags, and dependency versions (`hx cache artifacts`)
- **Zero-config BHC experience** - backend auto-detection, bundled toolchain install, platform matching, and doctor checks
- **`hx plugins trust` / `hx plugins untrust`** - explicit per-project trust for local plugins (see Security)
- `Version` now models 4-part versions (e.g. cabal `3.12.1.0`) without lossy patch-component folding

### Security
- **Toolchain download verification** - GHC, Cabal, and BHC archives are now verified against their published SHA-256 checksums before installation; previously downloaded archives are re-verified before reuse. Installs refuse to proceed without a published checksum unless `HX_ALLOW_UNVERIFIED_DOWNLOADS=1` is set
- **Project-local plugins require trust** - `.hx/plugins/*.scm` scripts no longer run automatically when building a freshly cloned project; grant trust per project with `hx plugins trust` (recorded in the global config, never in the repo itself)
- **Plugin hook timeouts are enforced** - `[plugins].hook_timeout_ms` (default 5000) now actually cancels hung hooks instead of stalling builds forever; set to 0 to disable
- **Archive extraction hardening** - zip and tar extraction reject entries that would escape the destination directory (zip-slip / path traversal)
- **Verified self-update** - `hx upgrade` downloads the release archive, verifies its published `.sha256`, and only then replaces the binary
- **install.sh requires checksums** - the installer now fails instead of warning when checksum verification is impossible (override with `HX_ALLOW_UNVERIFIED=1`), and pins curl/wget to HTTPS + TLS 1.2
- **BHC Platform key pinning** - `HX_BHC_PLATFORM_PUBKEY` pins an independent Ed25519 trust root for snapshot signatures; a warning is emitted when the key comes from the registry itself
- **Honest `hx audit`** - removed the simulated vulnerability database; the command now states clearly that HSEC advisory integration is not yet available instead of fabricating results
- Cache directories are created with owner-only permissions (0700) on Unix

### Fixed
- Lockfile, cache indices, manifest, and global config are written atomically (temp file + rename), so an interrupted command can no longer corrupt them
- Watch mode ignores `dist-newstyle/`, `dist/`, `.hx/`, `.git/`, and `.stack-work/`, preventing rebuild loops when the project root is watched
- Crash fixes: compiler output lines ending in "Compiling", HTTP 304 responses without local index state, non-ASCII package names in `hx add`, and missing home directory no longer panic
- Unparseable `.cabal` version constraints now log a warning instead of being silently treated as unconstrained
- Lockfile read errors now include the file path

## [0.5.0] - 2026-02-02

### Added
- **BHC test and run commands** - Full BHC backend support for `hx test` and `hx run`, replacing previous stubs with implementations that generate manifests, detect the backend, and invoke `bhc test`/`bhc run`
- **`--backend` flag on init/new** - `hx init --backend bhc` and `hx new <template> --backend bhc` to scaffold projects with BHC from the start
- **Numeric project template** - `hx new numeric <name>` creates a BHC-optimized numeric computing project with hmatrix, vector, statistics, and massiv dependencies
- **Server project template** - `hx new server <name>` creates a BHC-optimized web server project with Servant, Warp, and WAI dependencies
- **BHC Platform curated snapshots** - Stackage-like curated package sets for BHC
  - `hx bhc-platform list` - List available BHC Platform snapshots
  - `hx bhc-platform info <platform>` - Show snapshot details and packages
  - `hx bhc-platform set <platform>` - Set snapshot for current project
  - `bhc-platform-2026.1` initial snapshot with ~70 curated packages
  - `[bhc-platform]` configuration section in hx.toml
  - Lock/resolver integration for pinning BHC Platform package versions
- **WinGet distribution** - `winget install raskell-io.hx` now available on Windows ([winget-pkgs#333584](https://github.com/microsoft/winget-pkgs/pull/333584))

### Changed
- Template system now supports `{{backend_config}}` substitution for compiler backend configuration
- `BhcPlatform` snapshot type added to the solver alongside Stackage LTS/Nightly
- `BhcPlatformConfig` added to manifest with `snapshot`, `allow_newer`, and `extra_deps` fields

### Fixed
- Pre-existing clippy warnings across hx-bhc, hx-cabal, hx-doctor, and hx-cli (collapsible_if, wildcard_in_or_patterns, too_many_arguments)

## [0.4.0] - 2026-01-18

### Added
- **BHC (Basel Haskell Compiler) support** - Alternative compiler backend
  - New `hx-compiler` crate with `CompilerBackend` trait abstraction
  - New `hx-bhc` crate implementing BHC backend
  - `[compiler]` section in hx.toml for backend configuration
  - `--backend` flag to override compiler selection
  - BHC profiles: default, server, numeric, edge
- **Comprehensive benchmarks and testing**
  - CLI benchmarks with Criterion (startup, init, doctor, config, clean, completions)
  - 15+ end-to-end integration tests for complete workflows
  - Benchmark comparison script (`scripts/benchmark-comparison.sh`)
  - 430+ unit tests across all crates

### Changed
- Compiler abstraction layer enables future compiler integrations
- Updated documentation with benchmark results and testing guide

## [0.3.6] - 2026-01-17

### Added
- **Stackage CLI commands**
  - `hx stackage list` - List available snapshots (--lts, --nightly)
  - `hx stackage info <snapshot>` - Show snapshot details
  - `hx stackage set <snapshot>` - Set snapshot for project
- **Cross-compilation enhancements**
  - `--target` flag for build, test, and run commands
  - Support for x86_64-linux-gnu, aarch64-linux-gnu, wasm32-wasi, and more
- **Stackage snapshot support in lockfiles**
  - `[toolchain] snapshot = "lts-22.7"` configuration
  - Automatic resolver selection from snapshot

### Fixed
- Improved preprocessor tool discovery (alex, happy, hsc2hs, c2hs)
- Better hsc2hs support with proper include paths

## [0.3.5] - 2026-01-17

### Added
- **Native build advanced features**
  - Preprocessor support: alex (.x), happy (.y), hsc2hs (.hsc), c2hs (.chs)
  - Parallel module compilation
  - Fingerprint-based incremental builds
  - Automatic fallback to cabal for complex projects

### Fixed
- Use hx-managed toolchain path for native builds and server
- Handle missing parent directory in ghc_path for server
- Edge case handling and robustness improvements

## [0.3.0] - 2026-01-17

### Added
- **install.sh** - One-liner installation script
- **Global configuration** - `~/.config/hx/config.toml` for user defaults
- **Smart defaults for hx init**
  - Auto-detect project name from directory
  - Intelligent default GHC version selection
  - Simplified interactive prompts
- **Shell completions auto-install**
  - Automatically install completions on first run
  - Support for bash, zsh, fish detection
- **New dependency commands**
  - `hx info <package>` - Show package details from Hackage
  - `hx list` - Alias for `hx deps list`
  - `hx tree` - Alias for `hx deps tree`
  - `hx update` - Update dependencies to latest compatible versions
  - `hx outdated` - Check for available dependency updates
  - `hx why <package>` - Show why a dependency is included
- **Enhanced hx add/remove**
  - Version constraint support: `hx add aeson@^2.2`
  - Automatic hx.toml synchronization

### Changed
- Improved CLI test infrastructure
- Better error messages with context

## [0.2.0] - 2026-01-16

### Added
- **hx-solver crate** - Native dependency resolver written in Rust
  - Version constraint parsing and solving
  - Hackage index loading and caching
  - Build plan generation
- **hx-lsp crate** - Language server protocol support
  - HLS process management
  - Diagnostic forwarding
- **Native build mode** (`hx build --native`)
  - Direct GHC invocation for simple projects
  - 5.6x faster cold builds vs cabal
  - 7.8x faster incremental builds
- **Watch mode** (`hx watch`)
  - File change detection with notify
  - Automatic rebuild on save
  - Support for `hx watch test`, `hx watch build`
- **Coverage reporting** (`hx coverage`)
  - HPC integration
  - HTML and JSON output formats
  - Threshold checking for CI
- **Server commands**
  - `hx server start` - Start HLS in background
  - `hx server stop` - Stop HLS
  - `hx server status` - Check HLS status
  - `hx server restart` - Restart HLS

### Improved
- Performance optimizations across all commands
- Better Hackage integration

## [0.1.1] - 2026-01-16

### Added
- `hx completions <shell>` - Generate shell completions for bash, zsh, fish, PowerShell
- `hx upgrade` - Self-update to latest version from GitHub releases
- `hx upgrade --check` - Check for updates without installing
- `hx upgrade --target <version>` - Install a specific version

### Improved
- Enhanced error messages with actionable fix suggestions
- Added convenience error constructors with intelligent default fixes
- Toolchain missing errors now suggest both ghcup and hx commands
- Build errors analyze content to suggest relevant fixes

## [0.1.0] - 2026-01-15

### Added

#### Core Commands
- `hx init` - Initialize new Haskell projects with `--bin`, `--lib`, `--name`, `--dir` options
- `hx build` - Build projects via Cabal with `--release`, `--jobs`, `--target` options
- `hx test` - Run tests with optional `--pattern` matching
- `hx run` - Build and run executables, passing arguments through
- `hx repl` - Start an interactive GHCi session
- `hx check` - Fast type-checking (alias to build)
- `hx clean` - Clean build artifacts with `--global` option

#### Dependency Management
- `hx lock` - Generate deterministic lockfile (`hx.lock`) with package versions and fingerprints
- `hx sync` - Build with locked dependencies, verify toolchain compatibility
- `hx add` - Add dependencies to `.cabal` file
- `hx rm` - Remove dependencies from `.cabal` file

#### Code Quality
- `hx fmt` - Format Haskell source files with fourmolu/ormolu, supports `--check` mode
- `hx lint` - Lint with hlint, supports `--fix` for auto-fixes

#### Toolchain Management
- `hx toolchain status` - Show installed GHC, Cabal, GHCup, HLS versions
- `hx toolchain install` - Install toolchain components via GHCup
- `hx toolchain use` - Switch active toolchain version or use project settings

#### Diagnostics
- `hx doctor` - Comprehensive diagnostics with actionable fix suggestions

#### Configuration
- `hx.toml` manifest format with project, toolchain, format, lint sections
- `hx.lock` TOML lockfile format with fingerprint verification
- Environment variable support: `HX_VERBOSE`, `HX_QUIET`, `HX_NO_COLOR`, `HX_CONFIG_FILE`, etc.

#### Developer Experience
- Global `--verbose`, `--quiet`, `--no-color`, `--config-file` flags
- Colored output with automatic terminal detection
- Progress spinners for long-running operations
- Structured error messages with fix suggestions
- Warning system with deduplication (`warn_user_once!`)

### Architecture
- Rust workspace with 11 crates: `hx-cli`, `hx-core`, `hx-config`, `hx-lock`, `hx-toolchain`, `hx-cabal`, `hx-cache`, `hx-doctor`, `hx-ui`, `hx-telemetry`, `hx-warnings`
- Async runtime with Tokio
- Structured logging with tracing
- UV-inspired patterns: Printer abstraction, Combine trait, EnvVars constants

### Testing
- 26 automated tests
- Integration test infrastructure with assert_cmd
- CI/CD with GitHub Actions (Linux, macOS, Windows)

[Unreleased]: https://github.com/arcanist-sh/hx/compare/v0.12.0...HEAD
[0.12.0]: https://github.com/arcanist-sh/hx/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/arcanist-sh/hx/compare/v0.10.1...v0.11.0
[0.10.1]: https://github.com/arcanist-sh/hx/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/arcanist-sh/hx/compare/v0.9.3...v0.10.0
[0.9.3]: https://github.com/arcanist-sh/hx/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/arcanist-sh/hx/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/arcanist-sh/hx/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/arcanist-sh/hx/compare/v0.8.2...v0.9.0
[0.8.2]: https://github.com/arcanist-sh/hx/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/arcanist-sh/hx/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/arcanist-sh/hx/compare/v0.7.16...v0.8.0
[0.7.16]: https://github.com/arcanist-sh/hx/compare/v0.7.15...v0.7.16
[0.7.15]: https://github.com/arcanist-sh/hx/compare/v0.7.14...v0.7.15
[0.7.14]: https://github.com/arcanist-sh/hx/compare/v0.7.13...v0.7.14
[0.7.13]: https://github.com/arcanist-sh/hx/compare/v0.7.12...v0.7.13
[0.7.12]: https://github.com/arcanist-sh/hx/compare/v0.7.11...v0.7.12
[0.7.11]: https://github.com/arcanist-sh/hx/compare/v0.7.10...v0.7.11
[0.7.10]: https://github.com/arcanist-sh/hx/compare/v0.7.9...v0.7.10
[0.7.9]: https://github.com/arcanist-sh/hx/compare/v0.7.8...v0.7.9
[0.7.8]: https://github.com/arcanist-sh/hx/compare/v0.7.7...v0.7.8
[0.7.7]: https://github.com/arcanist-sh/hx/compare/v0.7.6...v0.7.7
[0.7.6]: https://github.com/arcanist-sh/hx/compare/v0.7.5...v0.7.6
[0.7.5]: https://github.com/arcanist-sh/hx/compare/v0.7.4...v0.7.5
[0.7.4]: https://github.com/arcanist-sh/hx/compare/v0.7.3...v0.7.4
[0.7.3]: https://github.com/arcanist-sh/hx/compare/v0.7.2...v0.7.3
[0.7.2]: https://github.com/arcanist-sh/hx/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/arcanist-sh/hx/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/arcanist-sh/hx/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/arcanist-sh/hx/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/raskell-io/hx/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/raskell-io/hx/compare/v0.3.6...v0.4.0
[0.3.6]: https://github.com/raskell-io/hx/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/raskell-io/hx/compare/v0.3.0...v0.3.5
[0.3.0]: https://github.com/raskell-io/hx/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/raskell-io/hx/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/raskell-io/hx/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/raskell-io/hx/releases/tag/v0.1.0
