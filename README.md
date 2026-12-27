# fjell-lib-gcs · Rust

Read and write Items through the Cloud Storage REST API. A generation condition prevents replacing a newer object after a read.

[Source preview 0.1.0-alpha.1](https://github.com/fjellgrunn/rust-lib-gcs/tree/d39af15244cb974a2b3971950f3c42b1cebabd7b) · [Tests](tests) · [Integration checks](docs/playbooks.md)

## Replace an object conditionally

Read the object and its generation. Retain that generation as a precondition for the replacement. If a second writer has already changed the object, read the new generation before attempting another write.

**Public API** · `Gcs`

## Install in an application

Use Rust 1.89 or later with Git. Add this line under `[dependencies]` in `Cargo.toml`.

```toml
fjell-lib-gcs = { git = "https://github.com/fjellgrunn/rust-lib-gcs", rev = "d39af15244cb974a2b3971950f3c42b1cebabd7b" }
```

[API reference](https://getfjell.com/lib-gcs.html?language=rust) · [Diagram](https://getfjell.com/diagrams.html?language=rust#flow-lib-gcs) · [Dependencies](https://getfjell.com/architecture.html?language=rust#part-lib-gcs)

## Implementation details

An object name combines a dedicated prefix, a validated root-first route and
a .json suffix. Create requires generation zero. Replacement and deletion compare
the snapshot and pass the current generation. Keep the same ID type for each route
position. This layout is shared between the source previews. Import older objects
explicitly after verifying their paths and owners.

## Try this checkout

```sh
cargo test --locked --all-features
```

Use `Gcs::new(bucket, namespace, route, send)?` with the Reader and Store traits.
Supported bucket names are 3–63 lowercase letters, digits or interior hyphens.

The transport implements `FnMut(http::Request<Vec<u8>>) -> fjell_types::Result<http::Response<Vec<u8>>>`.
The adapter supplies the method, relative URI, content type and body. The application
binds requests to `https://storage.googleapis.com`, attaches a scoped credential,
checks TLS, disables redirects, bounds time and size, and returns the original status.
Do not copy a token into logs. An interrupted write requires reconciliation.
[The test transport](tests/support/mod.rs) accepts only a local emulator and no credentials.

## Component boundary

- Cargo crate `fjell-lib-gcs` exposes `fjell_lib_gcs`. See the [implementation](src/lib.rs) and [contract tests](tests).
- Related libraries · [types](https://github.com/fjellgrunn/rust-types) · [core](https://github.com/fjellgrunn/rust-core) · [validation](https://github.com/fjellgrunn/rust-validation) · [http-api](https://github.com/fjellgrunn/rust-http-api)
- The [component guide](https://getfjell.com/lib-gcs.html) compares roles across languages. The [Rust integration repository](https://github.com/fjellgrunn/rust) assembles the components.
- Use the checkout with Git available. Source dependencies, when present, use reviewed Git revisions. This preview has no package-registry release.

[Agent instructions](AGENTS.md) · [Playbooks](docs/playbooks.md) · [Implementation status](https://getfjell.com/languages.html#row-lib-gcs)

## Test with an isolated emulator

On Linux with Docker, Bash, curl and sha256sum, run the same test used in CI.

```sh
bash tests/with-emulator.sh cargo test --locked --all-features -- --include-ignored
```

The script starts a pinned, disposable emulator on loopback port 8788,
runs the tests and stops that container. Reserve the port before starting. No
cloud credentials are needed. The regular offline tests omit the emulator exercise.
An emulator cannot establish live IAM, quota or production consistency behavior.

The test script builds a pinned [emulator revision](https://github.com/fsouza/fake-gcs-server/commit/8426c55a045b0c410768237143eb3bfd1ba123c4)
in a disposable Go container. Version 1.56.1 ignored generation checks on deletes.
Keep the test that inserts another write immediately before a conditional delete.
Production code has no dependency on the emulator.
