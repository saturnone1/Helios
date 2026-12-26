# Rust dependency licenses (`host-rust`)

This table lists every third-party crate pinned in [`Cargo.lock`](Cargo.lock) at the time of writing, with the
SPDX license expression declared in each crate's own `Cargo.toml`. It was generated from
`cargo metadata --format-version 1 --locked` and is an inventory, not legal advice. Where a crate offers a
choice (`MIT OR Apache-2.0`), you may use it under either option.

The `host-rust` program itself is part of this repository and is licensed under GPL-3.0-only (see the
top-level [LICENSE](../LICENSE)). All crates listed here use permissive or weak-copyleft licenses that are
compatible with distribution inside a GPL-3.0 program; no listed crate is GPL-incompatible by its declared
expression. One crate offers `LGPL-2.1-or-later` as one of three alternatives; it can be used under MIT or Apache-2.0 instead.

When you distribute a `host-rust` binary, include this file, the top-level `LICENSE`, `NOTICE` and
`THIRD_PARTY_NOTICES.md`, and keep each crate's copyright and license text available (they ship inside the
crate sources, which `cargo vendor` or `cargo about` can collect). See the source-offer section of the
top-level README.

To regenerate: `cd host-rust && cargo metadata --format-version 1 --locked`, then list `name`, `version`,
`license` for every package that is not a workspace member.

221 crates.

| Crate | Version | License (SPDX) | Source |
|---|---|---|---|
| aho-corasick | 1.1.5 | Unlicense OR MIT | <https://github.com/BurntSushi/aho-corasick> |
| any_spawner | 0.3.0 | MIT | <https://github.com/leptos-rs/leptos> |
| anyhow | 1.0.105 | MIT OR Apache-2.0 | <https://github.com/dtolnay/anyhow> |
| ascii | 1.1.0 | Apache-2.0 OR MIT | <https://github.com/tomprogrammer/rust-ascii> |
| async-lock | 3.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-lock> |
| async-once-cell | 0.5.4 | MIT OR Apache-2.0 | <https://github.com/danieldg/async-once-cell> |
| async-trait | 0.1.92 | MIT OR Apache-2.0 | <https://github.com/dtolnay/async-trait> |
| attribute-derive | 0.11.0 | MIT OR Apache-2.0 | <https://github.com/ModProg/attribute-derive> |
| attribute-derive-macro | 0.11.0 | MIT | <https://github.com/ModProg/attribute-derive> |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | <https://github.com/cuviper/autocfg> |
| base16 | 0.2.1 | CC0-1.0 | <https://github.com/thomcc/rust-base16> |
| base64 | 0.22.1 | MIT OR Apache-2.0 | <https://github.com/marshallpierce/rust-base64> |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | <https://github.com/bitflags/bitflags> |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 | <https://github.com/fitzgen/bumpalo> |
| bytes | 1.12.2 | MIT | <https://github.com/tokio-rs/bytes> |
| camino | 1.2.6 | MIT OR Apache-2.0 | <https://github.com/camino-rs/camino> |
| cc | 1.13.0 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cc-rs> |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cfg-if> |
| chunked_transfer | 1.5.0 | MIT OR Apache-2.0 | <https://github.com/frewsxcv/rust-chunked-transfer> |
| codee | 0.3.5 | MIT OR Apache-2.0 | <https://github.com/Synphonyte/codee> |
| collection_literals | 1.0.3 | MIT | <https://github.com/staedoix/collection_literals> |
| config | 0.15.27 | MIT OR Apache-2.0 | <https://github.com/rust-cli/config-rs> |
| const-str | 1.1.0 | MIT | <https://github.com/Nugine/const-str> |
| const_format | 0.2.37 | Zlib | <https://github.com/rodrimati1992/const_format_crates/> |
| const_format_proc_macros | 0.2.37 | Zlib | <https://github.com/rodrimati1992/const_format_crates/> |
| const_str_slice_concat | 0.1.0 | MIT | <https://github.com/leptos-rs/leptos> |
| convert_case | 0.11.0 | MIT | <https://github.com/rutrum/convert-case> |
| convert_case | 0.6.0 | MIT | <https://github.com/rutrum/convert-case> |
| convert_case_extras | 0.2.0 | MIT | <https://github.com/rutrum/convert-case-extras> |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> |
| derive-where | 1.7.0 | MIT OR Apache-2.0 | <https://github.com/ModProg/derive-where> |
| digest | 0.10.7 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | <https://github.com/yaahc/displaydoc> |
| drain_filter_polyfill | 0.1.3 | MIT OR Apache-2.0 | <https://github.com/whentze/drain_filter_polyfill.git> |
| either | 1.19.0 | MIT OR Apache-2.0 | <https://github.com/rayon-rs/either> |
| either_of | 0.1.9 | MIT | <https://github.com/leptos-rs/leptos> |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | <https://github.com/indexmap-rs/equivalent> |
| erased | 0.1.2 | MIT | <https://github.com/JonathanBrouwer/erased> |
| errno | 0.3.15 | MIT OR Apache-2.0 | <https://github.com/lambda-fairy/rust-errno> |
| event-listener | 5.4.2 | Apache-2.0 OR MIT | <https://github.com/smol-rs/event-listener> |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT | <https://github.com/smol-rs/event-listener-strategy> |
| find-msvc-tools | 0.1.17 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cc-rs> |
| foreign-types | 0.3.2 | MIT/Apache-2.0 | <https://github.com/sfackler/foreign-types> |
| foreign-types-shared | 0.1.1 | MIT/Apache-2.0 | <https://github.com/sfackler/foreign-types> |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> |
| futures | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-executor | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-io | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> |
| generic-array | 0.14.7 | MIT | <https://github.com/fizyk20/generic-array.git> |
| gethostname | 1.1.0 | Apache-2.0 | <https://codeberg.org/swsnr/gethostname.rs.git> |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | <https://github.com/rust-random/getrandom> |
| gloo-net | 0.6.0 | MIT OR Apache-2.0 | <https://github.com/rustwasm/gloo> |
| gloo-utils | 0.2.0 | MIT OR Apache-2.0 | <https://github.com/rustwasm/gloo/tree/master/crates/utils> |
| guardian | 1.3.0 | MIT OR Apache-2.0 | <https://github.com/jonhoo/guardian.git> |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | <https://github.com/rust-lang/hashbrown> |
| hex | 0.4.3 | MIT OR Apache-2.0 | <https://github.com/KokaKiwi/rust-hex> |
| html-escape | 0.2.15 | MIT | <https://github.com/magiclen/html-escape> |
| http | 1.6.0 | MIT OR Apache-2.0 | <https://github.com/hyperium/http> |
| httpdate | 1.0.3 | MIT OR Apache-2.0 | <https://github.com/pyfisch/httpdate> |
| hydration_context | 0.3.2 | MIT | <https://github.com/leptos-rs/leptos> |
| icu_collections | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_locale_core | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_normalizer | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_properties | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_properties_data | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| icu_provider | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| idna | 1.1.0 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url/> |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | <https://github.com/hsivonen/idna_adapter> |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | <https://github.com/indexmap-rs/indexmap> |
| interpolator | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/ModProg/interpolator> |
| inventory | 0.3.25 | MIT OR Apache-2.0 | <https://github.com/dtolnay/inventory> |
| itertools | 0.14.0 | MIT OR Apache-2.0 | <https://github.com/rust-itertools/itertools> |
| itoa | 1.0.19 | MIT OR Apache-2.0 | <https://github.com/dtolnay/itoa> |
| js-sys | 0.3.107 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys> |
| konst | 0.2.20 | Zlib | <https://github.com/rodrimati1992/konst/> |
| konst_macro_rules | 0.2.19 | Zlib | <https://github.com/rodrimati1992/konst/> |
| leptos | 0.8.23 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_config | 0.8.10 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_dom | 0.8.8 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_hot_reload | 0.8.7 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_macro | 0.8.20 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_router | 0.8.17 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_router_macro | 0.8.7 | MIT | <https://github.com/leptos-rs/leptos> |
| leptos_server | 0.8.8 | MIT | <https://github.com/leptos-rs/leptos> |
| libc | 0.2.191 | MIT OR Apache-2.0 | <https://github.com/rust-lang/libc> |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/sunfishcode/linux-raw-sys> |
| litemap | 0.8.3 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| log | 0.4.35 | MIT OR Apache-2.0 | <https://github.com/rust-lang/log> |
| manyhow | 0.14.1 | MIT OR Apache-2.0 | <https://github.com/ModProg/manyhow> |
| manyhow-macros | 0.14.1 | MIT OR Apache-2.0 | <https://github.com/ModProg/manyhow> |
| memchr | 2.8.4 | Unlicense OR MIT | <https://github.com/BurntSushi/memchr> |
| next_tuple | 0.1.0 | MIT | <https://github.com/leptos-rs/leptos> |
| num-integer | 0.1.47 | MIT OR Apache-2.0 | <https://github.com/rust-num/num-integer> |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | <https://github.com/rust-num/num-traits> |
| oco_ref | 0.2.1 | MIT | <https://github.com/leptos-rs/leptos> |
| openssl | 0.10.82 | Apache-2.0 | <https://github.com/rust-openssl/rust-openssl> |
| openssl-macros | 0.1.1 | MIT/Apache-2.0 | crates.io/crates/openssl-macros |
| openssl-sys | 0.9.118 | MIT | <https://github.com/rust-openssl/rust-openssl> |
| or_poisoned | 0.1.0 | MIT | <https://github.com/leptos-rs/leptos> |
| parking | 2.2.1 | Apache-2.0 OR MIT | <https://github.com/smol-rs/parking> |
| paste | 1.0.15 | MIT OR Apache-2.0 | <https://github.com/dtolnay/paste> |
| pathdiff | 0.2.3 | MIT/Apache-2.0 | <https://github.com/Manishearth/pathdiff> |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url/> |
| pin-project | 1.2.0 | Apache-2.0 OR MIT | <https://github.com/taiki-e/pin-project> |
| pin-project-internal | 1.2.0 | Apache-2.0 OR MIT | <https://github.com/taiki-e/pin-project> |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT | <https://github.com/taiki-e/pin-project-lite> |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/pkg-config-rs> |
| potential_utf | 0.1.6 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| prettyplease | 0.3.0 | MIT OR Apache-2.0 | <https://github.com/dtolnay/prettyplease> |
| proc-macro-utils | 0.10.0 | MIT OR Apache-2.0 | <https://github.com/ModProg/proc-macro-utils> |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | <https://github.com/dtolnay/proc-macro2> |
| proc-macro2-diagnostics | 0.11.0 | MIT/Apache-2.0 | <https://github.com/SergioBenitez/proc-macro2-diagnostics> |
| quote | 1.0.47 | MIT OR Apache-2.0 | <https://github.com/dtolnay/quote> |
| quote-use | 0.9.0 | MIT | <https://github.com/ModProg/quote-use> |
| quote-use-macros | 0.9.0 | MIT | <https://github.com/ModProg/quote-use> |
| r-efi | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | <https://github.com/r-efi/r-efi> |
| reactive_graph | 0.2.16 | MIT | <https://github.com/leptos-rs/leptos> |
| reactive_stores | 0.4.4 | MIT | <https://github.com/leptos-rs/leptos> |
| reactive_stores_macro | 0.4.4 | MIT | <https://github.com/leptos-rs/leptos> |
| regex | 1.13.2 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> |
| rstml | 0.13.1 | MIT | <https://github.com/rs-tml/rstml> |
| rustc-hash | 2.1.4 | Apache-2.0 OR MIT | <https://github.com/rust-lang/rustc-hash> |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/djc/rustc-version-rs> |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/bytecodealliance/rustix> |
| rustversion | 1.0.23 | MIT OR Apache-2.0 | <https://github.com/dtolnay/rustversion> |
| rusty_enet | 0.4.1 | MIT | <https://github.com/jabuwu/rusty_enet> |
| same-file | 1.0.6 | Unlicense/MIT | <https://github.com/BurntSushi/same-file> |
| semver | 1.0.28 | MIT OR Apache-2.0 | <https://github.com/dtolnay/semver> |
| send_wrapper | 0.6.0 | MIT/Apache-2.0 | <https://github.com/thk1/send_wrapper> |
| serde | 1.0.230 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | <https://github.com/serde-rs/json> |
| serde_qs | 0.15.0 | MIT/Apache-2.0 | <https://github.com/samscott89/serde_qs> |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> |
| server_fn | 0.8.13 | MIT | <https://github.com/leptos-rs/leptos> |
| server_fn_macro | 0.8.12 | MIT | <https://github.com/leptos-rs/leptos> |
| server_fn_macro_default | 0.8.6 | MIT | <https://github.com/leptos-rs/leptos> |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/hashes> |
| shlex | 2.0.1 | MIT OR Apache-2.0 | <https://github.com/comex/rust-shlex> |
| slab | 0.4.12 | MIT | <https://github.com/tokio-rs/slab> |
| slotmap | 1.1.1 | Zlib | <https://github.com/orlp/slotmap> |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | <https://github.com/smallvec/smallvec> |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | <https://github.com/storyyeller/stable_deref_trait> |
| syn | 2.0.119 | MIT OR Apache-2.0 | <https://github.com/dtolnay/syn> |
| syn | 3.0.10 | MIT OR Apache-2.0 | <https://github.com/dtolnay/syn> |
| synstructure | 0.14.0 | MIT | <https://github.com/mystor/synstructure> |
| tachys | 0.2.19 | MIT | <https://github.com/leptos-rs/leptos> |
| thiserror | 1.0.69 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> |
| throw_error | 0.3.1 | MIT | <https://github.com/leptos-rs/leptos> |
| tiny_http | 0.12.0 | MIT OR Apache-2.0 | <https://github.com/tiny-http/tiny-http> |
| tinystr | 0.8.5 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| tokio | 1.54.2 | MIT | <https://github.com/tokio-rs/tokio> |
| toml | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> |
| typed-builder | 0.23.2 | MIT OR Apache-2.0 | <https://github.com/idanarye/rust-typed-builder> |
| typed-builder-macro | 0.23.2 | MIT OR Apache-2.0 | <https://github.com/idanarye/rust-typed-builder> |
| typenum | 1.20.1 | MIT OR Apache-2.0 | <https://github.com/paholg/typenum> |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | <https://github.com/dtolnay/unicode-ident> |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 | <https://github.com/unicode-rs/unicode-segmentation> |
| unicode-xid | 0.2.6 | MIT OR Apache-2.0 | <https://github.com/unicode-rs/unicode-xid> |
| url | 2.5.9 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | <https://github.com/hsivonen/utf8_iter> |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | <https://github.com/hsivonen/utf_types> |
| uuid | 1.29.3 | Apache-2.0 OR MIT | <https://github.com/uuid-rs/uuid> |
| vcpkg | 0.2.15 | MIT/Apache-2.0 | <https://github.com/mcgoo/vcpkg-rs> |
| version_check | 0.9.5 | MIT/Apache-2.0 | <https://github.com/SergioBenitez/version_check> |
| walkdir | 2.5.1 | Unlicense/MIT | <https://github.com/BurntSushi/walkdir> |
| wasapi | 0.28.0 | MIT | <https://github.com/HEnquist/wasapi-rs> |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen> |
| wasm-bindgen-futures | 0.4.80 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures> |
| wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro> |
| wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support> |
| wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared> |
| wasm-streams | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/MattiasBuelens/wasm-streams/> |
| wasm_split_helpers | 0.2.3 | MIT OR Apache-2.0 | <https://github.com/WorldSEnder/wasm-split-prototype> |
| wasm_split_macros | 0.2.2 | MIT OR Apache-2.0 | <https://github.com/WorldSEnder/wasm-split-prototype> |
| web-sys | 0.3.107 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys> |
| winapi-util | 0.1.11 | Unlicense OR MIT | <https://github.com/BurntSushi/winapi-util> |
| windows | 0.62.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-core | 0.62.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-future | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-result | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |
| winnow | 1.0.5 | MIT | <https://github.com/winnow-rs/winnow> |
| writeable | 0.6.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| x11rb | 0.13.2 | MIT OR Apache-2.0 | <https://github.com/psychon/x11rb> |
| x11rb-protocol | 0.13.2 | MIT OR Apache-2.0 | <https://github.com/psychon/x11rb> |
| xxhash-rust | 0.8.21 | BSL-1.0 | <https://github.com/DoumanAsh/xxhash-rust> |
| yoke | 0.8.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| yoke-derive | 0.8.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zerofrom | 0.1.8 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/utils> |
| zerotrie | 0.2.5 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zerovec | 0.11.9 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zerovec-derive | 0.11.7 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> |
| zmij | 1.0.23 | MIT | <https://github.com/dtolnay/zmij> |
