//! Die WASI-Schnittstellen, die PlanoraCAD einem Plug-in anbietet – die einzige Liste dafür.
//! `cargo planora check` lehnt jeden anderen `wasi:`-Import ab; der Host prüft in einem Test, dass
//! sein Linker (`wasmtime_wasi::p2::add_to_linker_sync`) genau diese Schnittstellen anbietet.

/// Paket und Schnittstelle, ohne Version (`wasi:<paket>/<schnittstelle>`).
pub const WASI_INTERFACES: &[&str] = &[
    "wasi:cli/environment",
    "wasi:cli/exit",
    "wasi:cli/stderr",
    "wasi:cli/stdin",
    "wasi:cli/stdout",
    "wasi:cli/terminal-input",
    "wasi:cli/terminal-output",
    "wasi:cli/terminal-stderr",
    "wasi:cli/terminal-stdin",
    "wasi:cli/terminal-stdout",
    "wasi:clocks/monotonic-clock",
    "wasi:clocks/wall-clock",
    "wasi:filesystem/preopens",
    "wasi:filesystem/types",
    "wasi:io/error",
    "wasi:io/poll",
    "wasi:io/streams",
    "wasi:random/insecure",
    "wasi:random/insecure-seed",
    "wasi:random/random",
    "wasi:sockets/instance-network",
    "wasi:sockets/ip-name-lookup",
    "wasi:sockets/network",
    "wasi:sockets/tcp",
    "wasi:sockets/tcp-create-socket",
    "wasi:sockets/udp",
    "wasi:sockets/udp-create-socket",
];

/// Die WASI-Fassung (Major, Minor) des Hosts: jede `0.2.x` passt (wasmtime bindet Importe einer
/// semver-verträglichen Fassung).
pub const WASI_VERSION: (u64, u64) = (0, 2);

/// Bietet der Host den Import `name` an (`wasi:cli/environment@0.2.3`)? Ohne Version nicht.
pub fn wasi_import_ok(name: &str) -> bool {
    let Some((schnittstelle, version)) = name.split_once('@') else {
        return false;
    };
    let Ok(v) = semver::Version::parse(version) else {
        return false;
    };
    (v.major, v.minor) == WASI_VERSION && WASI_INTERFACES.contains(&schnittstelle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fassung_und_name() {
        assert!(wasi_import_ok("wasi:cli/environment@0.2.0"));
        assert!(wasi_import_ok("wasi:io/streams@0.2.12"));
        for nein in [
            "wasi:cli/environment",
            "wasi:cli/environment@0.3.0",
            "wasi:cli/environment@1.0.0",
            "wasi:cli/run@0.2.0",
            "wasi:http/types@0.2.0",
            "wasi:cli/environment@x",
        ] {
            assert!(!wasi_import_ok(nein), "{nein}");
        }
    }
}
