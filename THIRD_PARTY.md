# Third-party dependency inventory

Upstream license declarations for the locked app and the standalone Candle example. The example's GPU bindings are optional dependencies of that **example package**, not Workbench features. Not all entries apply to each build. Include all applicable upstream license and notice texts when distributing a binary. No dependency source, GPU driver/toolkit, browser or Copilot CLI is bundled.

| Cargo package | Version | Declared license | Used by |
|---|---|---|---|
| [ahash](https://crates.io/crates/ahash/0.8.17) | 0.8.17 | MIT OR Apache-2.0 | Candle example |
| [aho-corasick](https://crates.io/crates/aho-corasick/1.1.5) | 1.1.5 | Unlicense OR MIT | Candle example |
| [allocator-api2](https://crates.io/crates/allocator-api2/0.2.22) | 0.2.22 | MIT OR Apache-2.0 | Candle example |
| [android_system_properties](https://crates.io/crates/android_system_properties/0.1.7) | 0.1.7 | MIT OR Apache-2.0 | App |
| [anyhow](https://crates.io/crates/anyhow/1.0.105) | 1.0.105 | MIT OR Apache-2.0 | Candle example |
| [ascii](https://crates.io/crates/ascii/1.1.0) | 1.1.0 | Apache-2.0 OR MIT | App |
| [autocfg](https://crates.io/crates/autocfg/1.5.2) | 1.5.2 | Apache-2.0 OR MIT | App, Candle example |
| [base64](https://crates.io/crates/base64/0.13.1) | 0.13.1 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [bit-set](https://crates.io/crates/bit-set/0.8.0) | 0.8.0 | Apache-2.0 OR MIT | Candle example |
| [bit-vec](https://crates.io/crates/bit-vec/0.8.0) | 0.8.0 | Apache-2.0 OR MIT | Candle example |
| [bitflags](https://crates.io/crates/bitflags/2.13.2) | 2.13.2 | MIT OR Apache-2.0 | App, Candle example |
| [block-buffer](https://crates.io/crates/block-buffer/0.10.4) | 0.10.4 | MIT OR Apache-2.0 | App, Candle example |
| [block2](https://crates.io/crates/block2/0.6.2) | 0.6.2 | MIT | Candle example |
| [bumpalo](https://crates.io/crates/bumpalo/3.20.4) | 3.20.4 | MIT OR Apache-2.0 | App, Candle example |
| [bytemuck](https://crates.io/crates/bytemuck/1.25.2) | 1.25.2 | Zlib OR Apache-2.0 OR MIT | Candle example |
| [bytemuck_derive](https://crates.io/crates/bytemuck_derive/1.12.1) | 1.12.1 | Zlib OR Apache-2.0 OR MIT | Candle example |
| [byteorder](https://crates.io/crates/byteorder/1.5.1) | 1.5.1 | Unlicense OR MIT | Candle example |
| [candle-core](https://crates.io/crates/candle-core/0.11.1) | 0.11.1 | MIT OR Apache-2.0 | Candle example |
| [candle-kernels](https://crates.io/crates/candle-kernels/0.11.1) | 0.11.1 | MIT OR Apache-2.0 | Candle example |
| [candle-metal-kernels](https://crates.io/crates/candle-metal-kernels/0.11.1) | 0.11.1 | MIT OR Apache-2.0 | Candle example |
| [castaway](https://crates.io/crates/castaway/0.2.4) | 0.2.4 | MIT | Candle example |
| [cc](https://crates.io/crates/cc/1.14.0) | 1.14.0 | MIT OR Apache-2.0 | App |
| [cfg-if](https://crates.io/crates/cfg-if/1.0.5) | 1.0.5 | MIT OR Apache-2.0 | App, Candle example |
| [cfg_aliases](https://crates.io/crates/cfg_aliases/0.2.2) | 0.2.2 | MIT | App, Candle example |
| [chrono](https://crates.io/crates/chrono/0.4.46) | 0.4.46 | MIT OR Apache-2.0 | App |
| [chunked_transfer](https://crates.io/crates/chunked_transfer/1.5.0) | 1.5.0 | MIT OR Apache-2.0 | App |
| [compact_str](https://crates.io/crates/compact_str/0.9.1) | 0.9.1 | MIT | Candle example |
| [constant_time_eq](https://crates.io/crates/constant_time_eq/0.6.2) | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 | Candle example |
| [core-foundation-sys](https://crates.io/crates/core-foundation-sys/0.8.7) | 0.8.7 | MIT OR Apache-2.0 | App |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.2.17) | 0.2.17 | MIT OR Apache-2.0 | App, Candle example |
| [crc32fast](https://crates.io/crates/crc32fast/1.5.6) | 1.5.6 | MIT OR Apache-2.0 | Candle example |
| [crossbeam-deque](https://crates.io/crates/crossbeam-deque/0.8.8) | 0.8.8 | MIT OR Apache-2.0 | Candle example |
| [crossbeam-epoch](https://crates.io/crates/crossbeam-epoch/0.9.21) | 0.9.21 | MIT OR Apache-2.0 | Candle example |
| [crossbeam-utils](https://crates.io/crates/crossbeam-utils/0.8.23) | 0.8.23 | MIT OR Apache-2.0 | Candle example |
| [crunchy](https://crates.io/crates/crunchy/0.2.4) | 0.2.4 | MIT | Candle example |
| [crypto-common](https://crates.io/crates/crypto-common/0.1.7) | 0.1.7 | MIT OR Apache-2.0 | App, Candle example |
| [ctrlc](https://crates.io/crates/ctrlc/3.4.7) | 3.4.7 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | App |
| [cudaforge](https://crates.io/crates/cudaforge/0.1.7) | 0.1.7 | MIT OR Apache-2.0 | Candle example |
| [cudarc](https://crates.io/crates/cudarc/0.19.10) | 0.19.10 | MIT OR Apache-2.0 | Candle example |
| [daachorse](https://crates.io/crates/daachorse/3.0.3) | 3.0.3 | MIT OR Apache-2.0 | Candle example |
| [darling](https://crates.io/crates/darling/0.20.11) | 0.20.11 | MIT | Candle example |
| [darling_core](https://crates.io/crates/darling_core/0.20.11) | 0.20.11 | MIT | Candle example |
| [darling_macro](https://crates.io/crates/darling_macro/0.20.11) | 0.20.11 | MIT | Candle example |
| [dary_heap](https://crates.io/crates/dary_heap/0.3.9) | 0.3.9 | MIT OR Apache-2.0 | Candle example |
| [derive_builder](https://crates.io/crates/derive_builder/0.20.2) | 0.20.2 | MIT OR Apache-2.0 | Candle example |
| [derive_builder_core](https://crates.io/crates/derive_builder_core/0.20.2) | 0.20.2 | MIT OR Apache-2.0 | Candle example |
| [derive_builder_macro](https://crates.io/crates/derive_builder_macro/0.20.2) | 0.20.2 | MIT OR Apache-2.0 | Candle example |
| [digest](https://crates.io/crates/digest/0.10.7) | 0.10.7 | MIT OR Apache-2.0 | App, Candle example |
| [dispatch2](https://crates.io/crates/dispatch2/0.3.1) | 0.3.1 | Zlib OR Apache-2.0 OR MIT | Candle example |
| [dyn-stack](https://crates.io/crates/dyn-stack/0.13.2) | 0.13.2 | MIT | Candle example |
| [dyn-stack-macros](https://crates.io/crates/dyn-stack-macros/0.1.3) | 0.1.3 | MIT | Candle example |
| [either](https://crates.io/crates/either/1.19.0) | 1.19.0 | MIT OR Apache-2.0 | Candle example |
| [enum-as-inner](https://crates.io/crates/enum-as-inner/0.6.1) | 0.6.1 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [env_home](https://crates.io/crates/env_home/0.1.0) | 0.1.0 | MIT OR Apache-2.0 | Candle example |
| [equivalent](https://crates.io/crates/equivalent/1.0.3) | 1.0.3 | Apache-2.0 OR MIT | App, Candle example |
| [errno](https://crates.io/crates/errno/0.3.15) | 0.3.15 | MIT OR Apache-2.0 | Candle example |
| [esaxx-rs](https://crates.io/crates/esaxx-rs/0.1.10) | 0.1.10 | Apache-2.0 | Candle example |
| [fancy-regex](https://crates.io/crates/fancy-regex/0.17.0) | 0.17.0 | MIT | Candle example |
| [fastrand](https://crates.io/crates/fastrand/2.5.0) | 2.5.0 | Apache-2.0 OR MIT | Candle example |
| [find-msvc-tools](https://crates.io/crates/find-msvc-tools/0.1.18) | 0.1.18 | MIT OR Apache-2.0 | App |
| [float8](https://crates.io/crates/float8/0.7.0) | 0.7.0 | MIT | Candle example |
| [fnv](https://crates.io/crates/fnv/1.0.7) | 1.0.7 | Apache-2.0 / MIT | Candle example |
| [foldhash](https://crates.io/crates/foldhash/0.2.0) | 0.2.0 | Zlib | Candle example |
| [fs2](https://crates.io/crates/fs2/0.4.3) | 0.4.3 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [futures-core](https://crates.io/crates/futures-core/0.3.34) | 0.3.34 | MIT OR Apache-2.0 | App |
| [futures-task](https://crates.io/crates/futures-task/0.3.34) | 0.3.34 | MIT OR Apache-2.0 | App |
| [futures-util](https://crates.io/crates/futures-util/0.3.34) | 0.3.34 | MIT OR Apache-2.0 | App |
| [gemm](https://crates.io/crates/gemm/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-c32](https://crates.io/crates/gemm-c32/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-c64](https://crates.io/crates/gemm-c64/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-common](https://crates.io/crates/gemm-common/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-f16](https://crates.io/crates/gemm-f16/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-f32](https://crates.io/crates/gemm-f32/0.19.0) | 0.19.0 | MIT | Candle example |
| [gemm-f64](https://crates.io/crates/gemm-f64/0.19.0) | 0.19.0 | MIT | Candle example |
| [generic-array](https://crates.io/crates/generic-array/0.14.7) | 0.14.7 | MIT | App, Candle example |
| [getrandom](https://crates.io/crates/getrandom/0.2.16) | 0.2.16 | MIT OR Apache-2.0 | App |
| [getrandom](https://crates.io/crates/getrandom/0.3.4) | 0.3.4 | MIT OR Apache-2.0 | Candle example |
| [getrandom](https://crates.io/crates/getrandom/0.4.4) | 0.4.4 | MIT OR Apache-2.0 | Candle example |
| [glob](https://crates.io/crates/glob/0.3.4) | 0.3.4 | MIT OR Apache-2.0 | Candle example |
| [half](https://crates.io/crates/half/2.7.1) | 2.7.1 | MIT OR Apache-2.0 | Candle example |
| [hashbrown](https://crates.io/crates/hashbrown/0.16.1) | 0.16.1 | MIT OR Apache-2.0 | Candle example |
| [hashbrown](https://crates.io/crates/hashbrown/0.17.2) | 0.17.2 | MIT OR Apache-2.0 | App, Candle example |
| [heck](https://crates.io/crates/heck/0.5.0) | 0.5.0 | MIT OR Apache-2.0 | Candle example |
| [hermit-abi](https://crates.io/crates/hermit-abi/0.5.3) | 0.5.3 | MIT OR Apache-2.0 | Candle example |
| [httpdate](https://crates.io/crates/httpdate/1.0.4) | 1.0.4 | MIT OR Apache-2.0 | App |
| [iana-time-zone](https://crates.io/crates/iana-time-zone/0.1.65) | 0.1.65 | MIT OR Apache-2.0 | App |
| [iana-time-zone-haiku](https://crates.io/crates/iana-time-zone-haiku/0.1.2) | 0.1.2 | MIT OR Apache-2.0 | App |
| [ident_case](https://crates.io/crates/ident_case/1.0.1) | 1.0.1 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [indexmap](https://crates.io/crates/indexmap/2.15.0) | 2.15.0 | Apache-2.0 OR MIT | App, Candle example |
| [itertools](https://crates.io/crates/itertools/0.14.0) | 0.14.0 | MIT OR Apache-2.0 | Candle example |
| [itoa](https://crates.io/crates/itoa/1.0.19) | 1.0.19 | MIT OR Apache-2.0 | App, Candle example |
| [js-sys](https://crates.io/crates/js-sys/0.3.107) | 0.3.107 | MIT OR Apache-2.0 | App, Candle example |
| [libc](https://crates.io/crates/libc/0.2.191) | 0.2.191 | MIT OR Apache-2.0 | App, Candle example |
| [libloading](https://crates.io/crates/libloading/0.9.1) | 0.9.1 | ISC | Candle example |
| [libm](https://crates.io/crates/libm/0.2.16) | 0.2.16 | MIT | Candle example |
| [linux-raw-sys](https://crates.io/crates/linux-raw-sys/0.12.1) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Candle example |
| [lock_api](https://crates.io/crates/lock_api/0.4.14) | 0.4.14 | MIT OR Apache-2.0 | Candle example |
| [log](https://crates.io/crates/log/0.4.35) | 0.4.35 | MIT OR Apache-2.0 | App, Candle example |
| [macro_rules_attribute](https://crates.io/crates/macro_rules_attribute/0.2.3) | 0.2.3 | Apache-2.0 OR MIT OR Zlib | Candle example |
| [macro_rules_attribute-proc_macro](https://crates.io/crates/macro_rules_attribute-proc_macro/0.2.3) | 0.2.3 | Apache-2.0 OR MIT OR Zlib | Candle example |
| [memchr](https://crates.io/crates/memchr/2.8.4) | 2.8.4 | Unlicense OR MIT | App, Candle example |
| [memmap2](https://crates.io/crates/memmap2/0.9.12) | 0.9.12 | MIT OR Apache-2.0 | Candle example |
| [minimal-lexical](https://crates.io/crates/minimal-lexical/0.2.1) | 0.2.1 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [monostate](https://crates.io/crates/monostate/0.1.18) | 0.1.18 | MIT OR Apache-2.0 | Candle example |
| [monostate-impl](https://crates.io/crates/monostate-impl/0.1.18) | 0.1.18 | MIT OR Apache-2.0 | Candle example |
| [nix](https://crates.io/crates/nix/0.30.1) | 0.30.1 | MIT | App, Candle example |
| [nom](https://crates.io/crates/nom/7.1.3) | 7.1.3 | MIT | Candle example |
| [num-complex](https://crates.io/crates/num-complex/0.4.6) | 0.4.6 | MIT OR Apache-2.0 | Candle example |
| [num-traits](https://crates.io/crates/num-traits/0.2.19) | 0.2.19 | MIT OR Apache-2.0 | App, Candle example |
| [num_cpus](https://crates.io/crates/num_cpus/1.17.0) | 1.17.0 | MIT OR Apache-2.0 | Candle example |
| [objc2](https://crates.io/crates/objc2/0.6.5) | 0.6.5 | MIT | App, Candle example |
| [objc2-core-foundation](https://crates.io/crates/objc2-core-foundation/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT | Candle example |
| [objc2-encode](https://crates.io/crates/objc2-encode/4.1.0) | 4.1.0 | MIT | App, Candle example |
| [objc2-foundation](https://crates.io/crates/objc2-foundation/0.3.2) | 0.3.2 | MIT | App, Candle example |
| [objc2-metal](https://crates.io/crates/objc2-metal/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT | Candle example |
| [once_cell](https://crates.io/crates/once_cell/1.21.4) | 1.21.4 | MIT OR Apache-2.0 | App, Candle example |
| [parking_lot](https://crates.io/crates/parking_lot/0.12.5) | 0.12.5 | MIT OR Apache-2.0 | Candle example |
| [parking_lot_core](https://crates.io/crates/parking_lot_core/0.9.12) | 0.9.12 | MIT OR Apache-2.0 | Candle example |
| [paste](https://crates.io/crates/paste/1.0.15) | 1.0.15 | MIT OR Apache-2.0 | Candle example |
| [pastey](https://crates.io/crates/pastey/0.2.3) | 0.2.3 | MIT OR Apache-2.0 | Candle example |
| [percent-encoding](https://crates.io/crates/percent-encoding/2.3.2) | 2.3.2 | MIT OR Apache-2.0 | App |
| [pin-project-lite](https://crates.io/crates/pin-project-lite/0.2.19) | 0.2.19 | Apache-2.0 OR MIT | App, Candle example |
| [ppv-lite86](https://crates.io/crates/ppv-lite86/0.2.21) | 0.2.21 | MIT OR Apache-2.0 | Candle example |
| [proc-macro2](https://crates.io/crates/proc-macro2/1.0.106) | 1.0.106 | MIT OR Apache-2.0 | App, Candle example |
| [pulp](https://crates.io/crates/pulp/0.22.3) | 0.22.3 | MIT | Candle example |
| [pulp-wasm-simd-flag](https://crates.io/crates/pulp-wasm-simd-flag/0.1.1) | 0.1.1 | MIT | Candle example |
| [quote](https://crates.io/crates/quote/1.0.47) | 1.0.47 | MIT OR Apache-2.0 | App, Candle example |
| [r-efi](https://crates.io/crates/r-efi/5.3.0) | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Candle example |
| [r-efi](https://crates.io/crates/r-efi/7.2.0) | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Candle example |
| [rand](https://crates.io/crates/rand/0.9.5) | 0.9.5 | MIT OR Apache-2.0 | Candle example |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.9.0) | 0.9.0 | MIT OR Apache-2.0 | Candle example |
| [rand_core](https://crates.io/crates/rand_core/0.9.5) | 0.9.5 | MIT OR Apache-2.0 | Candle example |
| [rand_distr](https://crates.io/crates/rand_distr/0.5.1) | 0.5.1 | MIT OR Apache-2.0 | Candle example |
| [raw-cpuid](https://crates.io/crates/raw-cpuid/11.6.0) | 11.6.0 | MIT | Candle example |
| [rayon](https://crates.io/crates/rayon/1.12.0) | 1.12.0 | MIT OR Apache-2.0 | Candle example |
| [rayon-cond](https://crates.io/crates/rayon-cond/0.4.0) | 0.4.0 | Apache-2.0/MIT | Candle example |
| [rayon-core](https://crates.io/crates/rayon-core/1.13.0) | 1.13.0 | MIT OR Apache-2.0 | Candle example |
| [reborrow](https://crates.io/crates/reborrow/0.5.5) | 0.5.5 | MIT | Candle example |
| [redox_syscall](https://crates.io/crates/redox_syscall/0.5.18) | 0.5.18 | MIT | Candle example |
| [regex](https://crates.io/crates/regex/1.13.2) | 1.13.2 | MIT OR Apache-2.0 | Candle example |
| [regex-automata](https://crates.io/crates/regex-automata/0.4.19) | 0.4.19 | MIT OR Apache-2.0 | Candle example |
| [regex-syntax](https://crates.io/crates/regex-syntax/0.8.12) | 0.8.12 | MIT OR Apache-2.0 | Candle example |
| [rustix](https://crates.io/crates/rustix/1.1.6) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Candle example |
| [rustversion](https://crates.io/crates/rustversion/1.0.23) | 1.0.23 | MIT OR Apache-2.0 | App, Candle example |
| [ryu](https://crates.io/crates/ryu/1.0.23) | 1.0.23 | Apache-2.0 OR BSL-1.0 | Candle example |
| [safetensors](https://crates.io/crates/safetensors/0.8.0) | 0.8.0 | Apache-2.0 | Candle example |
| [same-file](https://crates.io/crates/same-file/1.0.6) | 1.0.6 | Unlicense/MIT | Candle example |
| [scopeguard](https://crates.io/crates/scopeguard/1.2.0) | 1.2.0 | MIT OR Apache-2.0 | App, Candle example |
| [seq-macro](https://crates.io/crates/seq-macro/0.3.6) | 0.3.6 | MIT OR Apache-2.0 | Candle example |
| [serde](https://crates.io/crates/serde/1.0.230) | 1.0.230 | MIT OR Apache-2.0 | App, Candle example |
| [serde_core](https://crates.io/crates/serde_core/1.0.230) | 1.0.230 | MIT OR Apache-2.0 | App, Candle example |
| [serde_derive](https://crates.io/crates/serde_derive/1.0.230) | 1.0.230 | MIT OR Apache-2.0 | App, Candle example |
| [serde_json](https://crates.io/crates/serde_json/1.0.157) | 1.0.157 | MIT OR Apache-2.0 | App, Candle example |
| [serde_spanned](https://crates.io/crates/serde_spanned/0.6.9) | 0.6.9 | MIT OR Apache-2.0 | App |
| [sha2](https://crates.io/crates/sha2/0.10.9) | 0.10.9 | MIT OR Apache-2.0 | App, Candle example |
| [shlex](https://crates.io/crates/shlex/2.0.1) | 2.0.1 | MIT OR Apache-2.0 | App |
| [slab](https://crates.io/crates/slab/0.4.12) | 0.4.12 | MIT | App |
| [smallvec](https://crates.io/crates/smallvec/1.16.6) | 1.16.6 | MIT OR Apache-2.0 | Candle example |
| [spm_precompiled](https://crates.io/crates/spm_precompiled/0.1.4) | 0.1.4 | Apache-2.0 | Candle example |
| [stable_deref_trait](https://crates.io/crates/stable_deref_trait/1.2.1) | 1.2.1 | MIT OR Apache-2.0 | Candle example |
| [static_assertions](https://crates.io/crates/static_assertions/1.1.0) | 1.1.0 | MIT OR Apache-2.0 | Candle example |
| [strsim](https://crates.io/crates/strsim/0.11.1) | 0.11.1 | MIT | Candle example |
| [syn](https://crates.io/crates/syn/2.0.117) | 2.0.117 | MIT OR Apache-2.0 | App, Candle example |
| [syn](https://crates.io/crates/syn/3.0.10) | 3.0.10 | MIT OR Apache-2.0 | App, Candle example |
| [synstructure](https://crates.io/crates/synstructure/0.14.0) | 0.14.0 | MIT | Candle example |
| [sysctl](https://crates.io/crates/sysctl/0.6.0) | 0.6.0 | MIT | Candle example |
| [tempfile](https://crates.io/crates/tempfile/3.27.0) | 3.27.0 | MIT OR Apache-2.0 | Candle example |
| [thiserror](https://crates.io/crates/thiserror/1.0.69) | 1.0.69 | MIT OR Apache-2.0 | Candle example |
| [thiserror](https://crates.io/crates/thiserror/2.0.21) | 2.0.21 | MIT OR Apache-2.0 | Candle example |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/1.0.69) | 1.0.69 | MIT OR Apache-2.0 | Candle example |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/2.0.21) | 2.0.21 | MIT OR Apache-2.0 | Candle example |
| [tiny_http](https://crates.io/crates/tiny_http/0.12.0) | 0.12.0 | MIT OR Apache-2.0 | App |
| [tokenizers](https://crates.io/crates/tokenizers/0.23.2) | 0.23.2 | Apache-2.0 | Candle example |
| [toml](https://crates.io/crates/toml/0.8.23) | 0.8.23 | MIT OR Apache-2.0 | App |
| [toml_datetime](https://crates.io/crates/toml_datetime/0.6.11) | 0.6.11 | MIT OR Apache-2.0 | App |
| [toml_edit](https://crates.io/crates/toml_edit/0.22.27) | 0.22.27 | MIT OR Apache-2.0 | App |
| [toml_write](https://crates.io/crates/toml_write/0.1.2) | 0.1.2 | MIT OR Apache-2.0 | App |
| [tracing](https://crates.io/crates/tracing/0.1.45) | 0.1.45 | MIT | Candle example |
| [tracing-attributes](https://crates.io/crates/tracing-attributes/0.1.32) | 0.1.32 | MIT | Candle example |
| [tracing-core](https://crates.io/crates/tracing-core/0.1.37) | 0.1.37 | MIT | Candle example |
| [trash](https://crates.io/crates/trash/5.2.3) | 5.2.3 | MIT | App |
| [typed-path](https://crates.io/crates/typed-path/0.13.0) | 0.13.0 | MIT OR Apache-2.0 | Candle example |
| [typenum](https://crates.io/crates/typenum/1.20.1) | 1.20.1 | MIT OR Apache-2.0 | App, Candle example |
| [unicode-ident](https://crates.io/crates/unicode-ident/1.0.27) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | App, Candle example |
| [unicode-normalization-alignments](https://crates.io/crates/unicode-normalization-alignments/0.1.12) | 0.1.12 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation/1.14.0) | 1.14.0 | MIT OR Apache-2.0 | Candle example |
| [unicode_categories](https://crates.io/crates/unicode_categories/0.1.1) | 0.1.1 | MIT OR Apache-2.0 | Candle example |
| [urlencoding](https://crates.io/crates/urlencoding/2.1.3) | 2.1.3 | MIT | App |
| [version_check](https://crates.io/crates/version_check/0.9.5) | 0.9.5 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | App, Candle example |
| [walkdir](https://crates.io/crates/walkdir/2.5.1) | 2.5.1 | Unlicense/MIT | Candle example |
| [wasi](https://crates.io/crates/wasi/0.11.1+wasi-snapshot-preview1) | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | App |
| [wasip2](https://crates.io/crates/wasip2/1.0.4+wasi-0.2.12) | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Candle example |
| [wasm-bindgen](https://crates.io/crates/wasm-bindgen/0.2.130) | 0.2.130 | MIT OR Apache-2.0 | App, Candle example |
| [wasm-bindgen-macro](https://crates.io/crates/wasm-bindgen-macro/0.2.130) | 0.2.130 | MIT OR Apache-2.0 | App, Candle example |
| [wasm-bindgen-macro-support](https://crates.io/crates/wasm-bindgen-macro-support/0.2.130) | 0.2.130 | MIT OR Apache-2.0 | App, Candle example |
| [wasm-bindgen-shared](https://crates.io/crates/wasm-bindgen-shared/0.2.130) | 0.2.130 | MIT OR Apache-2.0 | App, Candle example |
| [which](https://crates.io/crates/which/7.0.3) | 7.0.3 | MIT | Candle example |
| [winapi](https://crates.io/crates/winapi/0.3.9) | 0.3.9 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [winapi-i686-pc-windows-gnu](https://crates.io/crates/winapi-i686-pc-windows-gnu/0.4.0) | 0.4.0 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [winapi-util](https://crates.io/crates/winapi-util/0.1.11) | 0.1.11 | Unlicense OR MIT | Candle example |
| [winapi-x86_64-pc-windows-gnu](https://crates.io/crates/winapi-x86_64-pc-windows-gnu/0.4.0) | 0.4.0 | MIT/Apache-2.0 (upstream legacy spelling for a choice) | Candle example |
| [windows](https://crates.io/crates/windows/0.56.0) | 0.56.0 | MIT OR Apache-2.0 | App |
| [windows-core](https://crates.io/crates/windows-core/0.56.0) | 0.56.0 | MIT OR Apache-2.0 | App |
| [windows-core](https://crates.io/crates/windows-core/0.62.2) | 0.62.2 | MIT OR Apache-2.0 | App |
| [windows-implement](https://crates.io/crates/windows-implement/0.56.0) | 0.56.0 | MIT OR Apache-2.0 | App |
| [windows-implement](https://crates.io/crates/windows-implement/0.60.2) | 0.60.2 | MIT OR Apache-2.0 | App |
| [windows-interface](https://crates.io/crates/windows-interface/0.56.0) | 0.56.0 | MIT OR Apache-2.0 | App |
| [windows-interface](https://crates.io/crates/windows-interface/0.59.3) | 0.59.3 | MIT OR Apache-2.0 | App |
| [windows-link](https://crates.io/crates/windows-link/0.2.1) | 0.2.1 | MIT OR Apache-2.0 | App, Candle example |
| [windows-result](https://crates.io/crates/windows-result/0.1.2) | 0.1.2 | MIT OR Apache-2.0 | App |
| [windows-result](https://crates.io/crates/windows-result/0.4.1) | 0.4.1 | MIT OR Apache-2.0 | App |
| [windows-strings](https://crates.io/crates/windows-strings/0.5.1) | 0.5.1 | MIT OR Apache-2.0 | App |
| [windows-sys](https://crates.io/crates/windows-sys/0.59.0) | 0.59.0 | MIT OR Apache-2.0 | App |
| [windows-sys](https://crates.io/crates/windows-sys/0.61.2) | 0.61.2 | MIT OR Apache-2.0 | Candle example |
| [windows-targets](https://crates.io/crates/windows-targets/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_aarch64_gnullvm](https://crates.io/crates/windows_aarch64_gnullvm/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_aarch64_msvc](https://crates.io/crates/windows_aarch64_msvc/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_i686_gnu](https://crates.io/crates/windows_i686_gnu/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_i686_gnullvm](https://crates.io/crates/windows_i686_gnullvm/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_i686_msvc](https://crates.io/crates/windows_i686_msvc/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_x86_64_gnu](https://crates.io/crates/windows_x86_64_gnu/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_x86_64_gnullvm](https://crates.io/crates/windows_x86_64_gnullvm/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [windows_x86_64_msvc](https://crates.io/crates/windows_x86_64_msvc/0.52.6) | 0.52.6 | MIT OR Apache-2.0 | App |
| [winnow](https://crates.io/crates/winnow/0.7.15) | 0.7.15 | MIT | App |
| [winsafe](https://crates.io/crates/winsafe/0.0.19) | 0.0.19 | MIT | Candle example |
| [wit-bindgen](https://crates.io/crates/wit-bindgen/0.57.1) | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Candle example |
| [yoke](https://crates.io/crates/yoke/0.8.4) | 0.8.4 | Unicode-3.0 | Candle example |
| [yoke-derive](https://crates.io/crates/yoke-derive/0.8.4) | 0.8.4 | Unicode-3.0 | Candle example |
| [zerocopy](https://crates.io/crates/zerocopy/0.8.66) | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | Candle example |
| [zerocopy-derive](https://crates.io/crates/zerocopy-derive/0.8.66) | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | Candle example |
| [zerofrom](https://crates.io/crates/zerofrom/0.1.8) | 0.1.8 | Unicode-3.0 | Candle example |
| [zerofrom-derive](https://crates.io/crates/zerofrom-derive/0.1.8) | 0.1.8 | Unicode-3.0 | Candle example |
| [zeroize](https://crates.io/crates/zeroize/1.9.2) | 1.9.2 | Apache-2.0 OR MIT | Candle example |
| [zeroize_derive](https://crates.io/crates/zeroize_derive/1.5.0) | 1.5.0 | Apache-2.0 OR MIT | Candle example |
| [zip](https://crates.io/crates/zip/9.9.0) | 9.9.0 | MIT | Candle example |
| [zmij](https://crates.io/crates/zmij/1.0.23) | 1.0.23 | MIT | App, Candle example |

| Browser QA package | Version | Declared license |
|---|---|---|
| playwright-core | 1.62.1 | Apache-2.0 |

Refresh the inventory from `cargo metadata --locked --all-features --format-version 1` for the app and example manifests, and from `package-lock.json` if dependencies change.

The optional GitHub Copilot helper is downloaded separately from its official release during explicit extension setup. It is not covered by this project’s Apache-2.0 license; refer to the provider’s terms and upstream notices.
