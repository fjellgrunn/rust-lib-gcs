[![Fjell Cloud Storage · Rust. Object names and typed keys.](https://raw.githubusercontent.com/fjellgrunn/.github/852d51c72c2be6148576036a765d66b113c54f45/art/rust-lib-gcs.jpg)](https://getfjell.com/lib-gcs.html?language=rust)

[Field guide](https://getfjell.com/lib-gcs.html?language=rust) · [Diagram](https://getfjell.com/diagrams.html?language=rust#flow-lib-gcs) · [Connections](https://getfjell.com/architecture.html?language=rust#part-lib-gcs) · [Playbook](https://github.com/fjellgrunn/rust-lib-gcs/blob/d39af15244cb974a2b3971950f3c42b1cebabd7b/docs/playbooks.md) · [For agents](https://getfjell.com/agents.html)

# Fjell lib-gcs for Rust

> Map a full key to an object name. Check that a second create preserves the first object and that each parent has its own path.

**Source preview · Rust 1.89+ · Apache-2.0**

Fjell Items in Google Cloud Storage with generation-guarded writes.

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
- Related Fjell dependencies in this language — [types](https://github.com/fjellgrunn/rust-types) · [core](https://github.com/fjellgrunn/rust-core) · [validation](https://github.com/fjellgrunn/rust-validation) · [http-api](https://github.com/fjellgrunn/rust-http-api)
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
