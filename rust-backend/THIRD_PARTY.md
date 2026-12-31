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
| tinyvec (transitive) | 1.13.3 | https://github.com/Lokathor/tinyvec | MIT |
| autocfg (build time) | 1.5.2 | https://github.com/cuviper/autocfg | MIT |

All offer MIT as a licensing option; most also offer Apache-2.0, and tinyvec
also offers Zlib. Copies of the upstream MIT texts and the normalization project
copyright notice are in `licenses/`. Keep these notices when redistributing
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
