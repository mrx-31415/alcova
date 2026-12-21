# Plugins inside the server, as WebAssembly

Can a plugin run in Alcova's own process, like a library, without a process of its own, and still be unable
to take the server down or reach what it wasn't given? A trial with [wasmtime](https://wasmtime.dev) and the
component model. Its own workspace: nothing here is built with Alcova.

| | |
|---|---|
| [`wit/plugin.wit`](wit/plugin.wit) | The interface: what Alcova offers a plugin (`host`) and what a plugin offers (`guest`) |
| [`plugins/quick-rate`](plugins/quick-rate/src/lib.rs) | `examples/plugins/quick-rate` in Rust: asks a few questions, rates the scene |
| [`plugins/misbehave`](plugins/misbehave/src/lib.rs) | Fails, hangs, eats memory, and reaches for sites and scenes it wasn't given |
| [`host`](host/src/main.rs) | Loads both, times them, and runs each misbehaviour beside quick-rate |
| [`wit-badge/badge.wit`](wit-badge/badge.wit) | A badge on a scene card: the smallest read-only interface |
| [`host/src/lib.rs`](host/src/lib.rs) | The badge host: manifests, grants, the projection and the checks |
| [`host/tests/badge.rs`](host/tests/badge.rs) | The badge's acceptance table, one test per row |
| [`plugins/badge-length`](plugins/badge-length/src/lib.rs) | A badge that behaves: the scene's length |
| [`plugins/badge-misbehave`](plugins/badge-misbehave/src/lib.rs) | A badge that fails, hangs, eats memory or returns a bad label; its first tag says which |
| [`plugins/badge-greedy`](plugins/badge-greedy/src/lib.rs) | A badge that imports the action host and sockets |
| [`fixtures`](fixtures) | Manifests: two valid, the rest made to be refused |

```sh
rustup target add wasm32-wasip2
cd experiments/12-wasm-plugins
cargo build --release --target wasm32-wasip2 -p quick-rate -p misbehave -p badge-length -p badge-misbehave -p badge-greedy
cargo test --release -p host
cargo run --release -p host
```

The tests and the run fail with an error status when a check stops holding. Alcova's own checks never build this
workspace: run it by hand after changing anything here.

The results are in [`docs/findings.md`](../../docs/findings.md#13-plugins-inside-the-server), and what was
decided from them in [`docs/decisions.md`](../../docs/decisions.md#plugins).

## A badge with least privilege

The first slot for real plugins ([X1](https://github.com/mrx-31415/alcova/issues/37)). The action interface above
hands a plugin a whole scene and functions to call; a badge gets neither.

| | The contract |
|---|---|
| Interface | `alcova:badge@0.1.0`, separate from `alcova:plugin`. The plugin exports `show` and imports nothing from Alcova |
| Input | One scene the person can see, as `scene-view`: title, duration and tags, each only if the manifest reads it and the person granted it. No id, path, file, key or rating |
| Output | `option<badge>`: a label of 1–24 characters, no control or invisible formatting characters, and a tone (plain, good, bad). Drawn as text |
| Checked before compiling | Manifest format 1, ID, version, a compatible interface (same 0.x minor, no newer than the host), known slots, known reads, no unknown fields, a file name and not a path, a unique ID |
| Checked before running | The component imports only WASI basics and the badge types; the plugin is the person's chosen provider; every read is granted; the scene is visible |
| Each call | A new store and instance, no folders, environment or arguments, output thrown away, 64 MB, 40–50 ms |
| Anything else | A refusal, trap, timeout, too much memory or a bad label gives the built-in badge |

The person chooses the provider; a manifest can't (an unknown field such as `default` is refused). A refused
call leaves no trace on the card: a hidden scene and a missing one give the same answer.

[`fixtures/length.toml`](fixtures/length.toml), the smallest valid manifest:

```toml
manifest = 1
id = "scene-length"
version = "0.1.0"
interface = "alcova:badge@0.1.0"
component = "badge_length.wasm"
slots = ["scene-badge"]
reads = ["scene.duration"]
```

What it shows and what it leaves open are in [findings](../../docs/findings.md#14-a-badge-plugin-with-least-privilege).
It proves nothing about native workers: a process the server starts can do what its user can, unless the
operating system confines it.

