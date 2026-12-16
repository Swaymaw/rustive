# From the Candle adapter to Native Rust

The Candle-specific adapter and its Workbench build flags from v0.10.0 were replaced in v0.10.1. [The current Native Rust guide and architecture diagram](native-rust.md) show how to run the same Candle code using your own registered Cargo kernel, with live tensor values stored in the worker. Older CPU Candle markers continue to opt into native mode. Remove any legacy GPU suffix and choose the device in the notebook source and its Cargo manifest.
