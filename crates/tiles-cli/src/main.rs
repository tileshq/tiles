//! The `tiles` binary: the `tiles` command with the data sources this build
//! registers through [`tiles_mcp::source::Source`] (ADR-031): with the
//! `warehouse` feature, which only the private build has, the `BigQuery` and
//! dbt warehouse (ADR-034); a build from the public tree registers none
//! (ADR-059).

use std::process::ExitCode;

use tiles_intent::TILES_VERSION;

const MARKER_HEAD: &[u8] = b"tiles-release-version=";
const MARKER_LEN: usize = MARKER_HEAD.len() + TILES_VERSION.len() + 1;

/// `tiles-release-version=<version>;`, with the version `tiles --version`
/// prints, as one run of bytes in the binary. A release binary cross-built
/// for a Mac its runner cannot run is checked by finding it whole
/// (scripts/check-release-version.sh, ADR-183): the bare version would also
/// match a dependency's path, such as glob 0.3.4's.
#[used]
static RELEASE_MARKER: [u8; MARKER_LEN] = release_marker();

const fn release_marker() -> [u8; MARKER_LEN] {
    let version = TILES_VERSION.as_bytes();
    let mut out = [b';'; MARKER_LEN];
    let mut i = 0;
    while i < MARKER_HEAD.len() {
        out[i] = MARKER_HEAD[i];
        i += 1;
    }
    let mut j = 0;
    while j < version.len() {
        out[MARKER_HEAD.len() + j] = version[j];
        j += 1;
    }
    out
}

fn main() -> ExitCode {
    // Read once, so no linker drops the marker as unused.
    std::hint::black_box(&RELEASE_MARKER);
    tiles_cli::main(&[])
}
