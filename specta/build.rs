//! Build script for configuring compiler and adapter support.
//!
//! This build script enables the `is_nightly` cfg when running on a nightly
//! compiler (or when `RUSTC_BOOTSTRAP` is set) so crate code can conditionally
//! compile nightly-specific behavior.
//!
//! It would be nice if this was built into Cargo 😅

fn main() {
    let is_nightly = std::env::var("RUSTC_BOOTSTRAP").is_ok()
        || rustc_version::version_meta()
            .map(|m| m.channel == rustc_version::Channel::Nightly)
            .unwrap_or(false);

    configure("is_nightly", is_nightly);

    // The descriptor reader for derives works without any built-in declarations. A build with just `function` or `collect` needs that reader, while `chrono04` also needs opaque arguments and `std` needs the complete set of builders.
    // Classify the macro invocations here so adding an external adapter never requires a public helper feature. Direct slice implementations such as SmallVec use neither macro.
    // These adapters implement both maps and sets. Document formats also use the map adapter, while the standard collections call the map builder directly.
    let sets = cfg!(any(
        feature = "indexmap2",
        feature = "heapless",
        feature = "bevy_ecs020",
    ));
    let maps = sets
        || cfg!(any(
            feature = "serde_json1",
            feature = "serde_yaml09",
            feature = "toml1",
            feature = "bson3"
        ));
    configure("specta_set_adapter", sets);
    configure("specta_map_adapter", maps);
    configure("specta_map", maps || cfg!(feature = "std"));
    let resolved = maps
        || cfg!(any(
            feature = "std",
            feature = "arrayvec",
            feature = "either1",
        ));
    let opaque = cfg!(any(
        feature = "std",
        feature = "ordered-float",
        feature = "chrono04"
    ));
    let custom = resolved
        || opaque
        || cfg!(any(
            feature = "semver1",
            feature = "smol_str03",
            feature = "bytes1",
            feature = "ulid3",
            feature = "uuid1",
            feature = "time03",
            feature = "jiff1",
            feature = "bigdecimal04",
            feature = "rust_decimal1",
            feature = "ipnetwork021",
            feature = "ipnetwork022",
            feature = "mac_address1",
            feature = "bytesize2",
            feature = "uhlc09",
            feature = "glam034",
            feature = "error-stack08",
            feature = "camino1",
        ));
    configure("specta_builtin", custom || cfg!(feature = "tokio1"));
    configure("specta_custom_builtin", custom);
    configure(
        "specta_resolved_param",
        resolved || cfg!(feature = "tokio1"),
    );
    configure("specta_opaque_param", opaque);
}

fn configure(name: &str, enabled: bool) {
    println!("cargo:rustc-check-cfg=cfg({name})");
    if enabled {
        println!("cargo:rustc-cfg={name}");
    }
}
