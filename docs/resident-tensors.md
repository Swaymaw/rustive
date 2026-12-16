# From the Candle adapter to native sessions

[Open the current native guide and architecture diagram](native-rust.md). The Candle-specific adapter and Workbench build flags from v0.10.0 were replaced in v0.10.1. Since v0.10.2, native is the only execution engine and no source marker or runtime switch is needed. Workbench still uses your registered Cargo kernel and normal Rust code, including for Candle. Older plain Candle comments can be removed; remove any legacy GPU-suffixed marker and select the device in ordinary Rust and its Cargo manifest instead.
