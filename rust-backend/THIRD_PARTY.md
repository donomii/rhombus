# Public dependencies

The frontend and compiler driver use the Rust standard library and local workspace
crates. The runtime uses these public Rust projects:

| Crate | Locked version | Public repository | License chosen for redistribution |
| --- | --- | --- | --- |
| num-bigint | 0.4.6 | https://github.com/rust-num/num-bigint | MIT |
| num-rational | 0.4.2 | https://github.com/rust-num/num-rational | MIT |
| num-traits | 0.2.19 | https://github.com/rust-num/num-traits | MIT |
| num-integer (transitive) | 0.1.47 | https://github.com/rust-num/num-integer | MIT |
| unicode-normalization | 0.1.25 | https://github.com/unicode-rs/unicode-normalization | MIT |
| unicode-case-mapping | 1.0.0 | https://github.com/yeslogic/unicode-case-mapping | Apache-2.0 |
| unicode-general-category | 1.1.0 | https://github.com/yeslogic/unicode-general-category | Apache-2.0 |
| unicode-segmentation | 1.12.0 | https://github.com/unicode-rs/unicode-segmentation | MIT |
| tinyvec (transitive) | 1.13.3 | https://github.com/Lokathor/tinyvec | MIT |
| autocfg (build time) | 1.5.2 | https://github.com/cuviper/autocfg | MIT |

The numeric, normalization and segmentation crates offer MIT as a licensing
option; most also offer Apache-2.0, and tinyvec also offers Zlib.
`unicode-general-category` and `unicode-case-mapping` are Apache-2.0 licensed. Copies of the upstream MIT texts and the normalization and
segmentation project copyright notices are in `licenses/`. Keep these notices
when redistributing
native executables. Exported projects include the same notices. The root Cargo
lockfile and exported-program lockfile pin versions and registry checksums.

`num-bigint` provides arbitrary-precision integers, and `num-rational` provides
normalized arbitrary-precision rationals. We use their public APIs rather than
copying numeric implementations. API reference:
https://docs.rs/num-rational/0.4.2/num_rational/type.BigRational.html

`unicode-normalization` supplies UAX #15 NFC, NFD, NFKC and NFKD normalization
with Unicode 17.0.0 data. Its `tinyvec` dependency supplies iterator buffering.
We call the crate's public iterator APIs; no normalization implementation or
tables are copied into this repository. Both lockfiles pin these crates and
exported projects include their notices. Public API reference:
https://docs.rs/unicode-normalization/0.1.25/unicode_normalization/

Rust and its standard library are supplied by the user's Rust toolchain, which
has its own public license notices. Native binaries also use the platform's
normal system libraries and linker. No Racket or Scheme runtime is embedded.

`unicode-segmentation` supplies extended Unicode grapheme cluster boundaries
according to UAX #29, pinned to version 1.12.0 and Unicode 16.0.0 data.
We use its public iterators; no implementation or Unicode tables are copied.
Its MIT license and copyright notice are exported with standalone projects.
Public API: https://docs.rs/unicode-segmentation/1.12.0/unicode_segmentation/

`unicode-general-category` by YesLogic Pty. Ltd. provides Unicode 16.0.0
General_Category lookups. We use its public API without copying tables or
implementation. Its Apache-2.0 license is retained in `licenses/` and exported
with standalone projects. This crate has no external dependencies. Public API:
https://docs.rs/unicode-general-category/1.1.0/unicode_general_category/

`unicode-case-mapping` by YesLogic Pty. Ltd. supplies Unicode 16.0.0 simple
character case folding. We use its public `case_folded` API without copying
implementation or data. It has no external dependencies. Its Apache-2.0 license
is in `licenses/` and accompanies standalone exports. Public API:
https://docs.rs/unicode-case-mapping/1.0.0/unicode_case_mapping/fn.case_folded.html


The native `Char.is_numeric` table is derived from the public Unicode 16.0.0
Character Database, `extracted/DerivedNumericType.txt` (Copyright © 2024 Unicode,
Inc.), distributed under Unicode License V3. Its Numeric_Type property includes
Decimal, Digit and Numeric values, including numeric Han ideographs. The merged
ranges are checked in at `crates/runtime/src/numeric_data.rs`; regeneration uses
our standard-library-only `tools/generate_numeric.rs`. The complete Unicode
copyright and permission notice is retained in `licenses/Unicode-3.0.txt` and
included in exported projects. No network access or generator is used at build
or runtime. Public source and license:
https://www.unicode.org/Public/16.0.0/ucd/extracted/DerivedNumericType.txt
https://www.unicode.org/license.txt


`crates/runtime/src/grapheme_data.rs` derives Grapheme_Cluster_Break and
Extended_Pictographic ranges from the public Unicode 16.0.0 Character Database
(Copyright © 2024 Unicode, Inc.), also under Unicode License V3. The existing
`licenses/Unicode-3.0.txt` notice accompanies the tables and all exported
projects. Our optional standard-library-only `tools/generate_grapheme_properties.rs`
regenerates them and validates the computed Hangul LV/LVT cycle. No upstream
implementation code is copied. Public data sources:
https://www.unicode.org/Public/16.0.0/ucd/auxiliary/GraphemeBreakProperty.txt
https://www.unicode.org/Public/16.0.0/ucd/emoji/emoji-data.txt


`crates/runtime/src/fold_data.rs` contains the 104 full case-fold expansions
(status F) from the public Unicode 16.0.0 `CaseFolding.txt` (Copyright © 2024
Unicode, Inc.), under Unicode License V3. It supplements the existing pinned
`unicode-case-mapping` crate's C+S API to implement default full C+F folding.
Our optional standard-library-only `tools/generate_full_fold.rs` validates that
every S record has an F override and excludes the locale-sensitive T records.
The complete `licenses/Unicode-3.0.txt` notice accompanies exported projects.
No upstream implementation code is copied. Public data source:
https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt


`crates/runtime/src/letter_data.rs` packs the Alphabetic, Lowercase and Uppercase
derived property ranges from the public Unicode 16.0.0 Character Database
(Copyright © 2024 Unicode, Inc.), under Unicode License V3. Our optional
standard-library-only `tools/generate_letter_properties.rs` checks source counts,
rejects overlapping records within each property and merges equal adjacent
flag ranges. The complete `licenses/Unicode-3.0.txt` notice accompanies the
embedded table in exported projects. No upstream implementation code is copied.
Public data source:
https://www.unicode.org/Public/16.0.0/ucd/DerivedCoreProperties.txt
