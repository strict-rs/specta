# specta-go

Generate a Go package from Rust types with `specta-go`, `specta-serde`, and the `derive` feature of `specta`.

```rust
use specta::{Type, Types};
use specta_go::Go;

#[derive(Type)]
struct Playlist {
    tracks: Vec<String>,
}

fn main() -> Result<(), specta_go::Error> {
    let types = Types::default().register::<Playlist>();
    Go::default()
        .package_name("music")
        .export_to("playlist.go", &types, specta_serde::Format)
}
```

The file declares `package music` and a `Playlist` struct with a slice of strings. To split a larger package into one file per named type, select `Layout::Files` and pass an output directory.

The [Go exporter](https://docs.rs/specta-go) represents data-carrying enums and intersections as `any`. If your application needs to distinguish variants at runtime, supply decoding logic for the chosen Serde representation.
