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

```sh
rustup target add wasm32-wasip2
cd experiments/12-wasm-plugins
cargo build --release --target wasm32-wasip2 -p quick-rate -p misbehave
cargo run --release -p host
```

The results are in [`docs/findings.md`](../../docs/findings.md#13-plugins-inside-the-server), and what was
decided from them in [`docs/decisions.md`](../../docs/decisions.md#plugins).
