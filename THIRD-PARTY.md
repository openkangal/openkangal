# Third-party software

OpenKangal is free software under the GNU Affero General Public License,
version 3 or later (see [LICENSE](LICENSE)). It uses the libraries below,
each under its own licence. This list is generated from the dependency
metadata by `tools/third_party.py` (do not edit it by hand); it names the
direct dependencies of the shipped crates. The libraries they use in turn are
listed by `cargo tree`, and `deny.toml` allows only permissive licences.

Fonts: the text of the program and of the PDF drawings is set in Roboto
(Apache License 2.0), bundled with the program.

| Crate | Version | Licence | Used by |
|---|---|---|---|
| [bytemuck](https://github.com/Lokathor/bytemuck) | 1.25.2 | Zlib OR Apache-2.0 OR MIT | kangal-app, kangal-card |
| [eframe](https://github.com/emilk/egui/tree/main/crates/eframe) | 0.37.0 | MIT OR Apache-2.0 | kangal-app |
| [faer](https://codeberg.org/sarah-quinones/faer) | 0.24.4 | MIT | kangal-condensed, kangal-fe, kangal-linsolve, kangal-rotor, kangal-sound, kangal-surface-waves, kangal-waves |
| [flate2](https://github.com/rust-lang/flate2-rs) | 1.1.11 | MIT OR Apache-2.0 | kangal-mcp, kangal-packed |
| [glam](https://github.com/bitshifter/glam-rs) | 0.34.3 | MIT OR Apache-2.0 | kangal-additive, kangal-analysis, kangal-app, kangal-artisan, kangal-bearing, kangal-cable, kangal-cage, kangal-cmd-analysis, kangal-cmd-assembly, kangal-cmd-base, kangal-cmd-composite, kangal-cmd-drafting, kangal-cmd-general, kangal-cmd-make, kangal-cmd-part, kangal-cmd-sketch, kangal-cmd-surface, kangal-cmd-texture, kangal-connect, kangal-core, kangal-crack, kangal-drafting, kangal-exchange, kangal-fasten, kangal-fatigue, kangal-float, kangal-flow, kangal-form, kangal-forming, kangal-generate, kangal-geom, kangal-ice, kangal-impact, kangal-implicit, kangal-kernel, kangal-layup, kangal-make, kangal-matdata, kangal-mesh, kangal-midsurface, kangal-model, kangal-motion, kangal-mould, kangal-notes, kangal-optics, kangal-particles, kangal-paths, kangal-pipe, kangal-plugin, kangal-post, kangal-report, kangal-sheet, kangal-shell, kangal-simjob, kangal-sketch, kangal-standard, kangal-topology, kangal-turbo, kangal-verify, kangal-volmesh, kangal-voxel |
| [image](https://github.com/image-rs/image) | 0.25.10 | MIT OR Apache-2.0 | kangal-app, kangal-cmd-analysis, kangal-core, kangal-model |
| [js-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys) | 0.3.107 | MIT OR Apache-2.0 | kangal-net |
| [keyring-core](https://github.com/open-source-cooperative/keyring-core.git) | 1.1.1 | MIT OR Apache-2.0 | kangal-net |
| [libc](https://github.com/rust-lang/libc) | 0.2.191 | MIT OR Apache-2.0 | kangal-simjob, kangal-update |
| [libloading](https://github.com/nagisa/rust_libloading/) | 0.8.9 | ISC | kangal-packed |
| [log](https://github.com/rust-lang/log) | 0.4.35 | MIT OR Apache-2.0 | kangal-app, kangal-cmd-analysis, kangal-core, kangal-geom, kangal-kernel, kangal-model, kangal-net, kangal-plugin, kangal-remote, kangal-update |
| [manifold-rust](https://github.com/larsbrubaker/manifold-rust) | 0.19.8 | Apache-2.0 | kangal-mesh |
| [png](https://github.com/image-rs/image-png) | 0.18.1 | MIT OR Apache-2.0 | kangal-app |
| [rfd](https://github.com/PolyMeilex/rfd) | 0.18.0 | MIT | kangal-app |
| [ring](https://github.com/briansmith/ring) | 0.17.14 | Apache-2.0 AND ISC | kangal-remote, kangal-update |
| [robust](https://github.com/georust/robust) | 1.2.0 | MIT OR Apache-2.0 | kangal-volmesh |
| [roxmltree](https://github.com/RazrFalcon/roxmltree) | 0.21.2 | MIT OR Apache-2.0 | kangal-packed |
| [rustls](https://github.com/rustls/rustls) | 0.23.49 | Apache-2.0 OR ISC OR MIT | kangal-net, kangal-remote |
| [secret-service](https://github.com/hwchen/secret-service-rs.git) | 5.2.0 | MIT OR Apache-2.0 | kangal-net |
| [security-framework](https://github.com/kornelski/rust-security-framework) | 3.7.0 | MIT OR Apache-2.0 | kangal-net |
| [serde](https://github.com/serde-rs/serde) | 1.0.229 | MIT OR Apache-2.0 | kangal-artisan, kangal-base, kangal-blocks, kangal-cage, kangal-cmd-analysis, kangal-composite, kangal-connect, kangal-core, kangal-drafting, kangal-exchange, kangal-geom, kangal-layup, kangal-loop, kangal-make, kangal-matdata, kangal-model, kangal-notes, kangal-optics, kangal-packed, kangal-plugin, kangal-post, kangal-remote, kangal-report, kangal-simjob, kangal-simulation, kangal-sketch, kangal-standard, kangal-turbo, kangal-twin, kangal-vault, kangal-walls |
| [serde_json](https://github.com/serde-rs/json) | 1.0.154 | MIT OR Apache-2.0 | kangal-app, kangal-cmd-assembly, kangal-cmd-base, kangal-cmd-graph, kangal-cmd-make, kangal-connect, kangal-core, kangal-drafting, kangal-exchange, kangal-implicit, kangal-macro, kangal-make, kangal-matdata, kangal-mcp, kangal-model, kangal-plugin, kangal-post, kangal-remote, kangal-report, kangal-run, kangal-simjob, kangal-simulation, kangal-sketch, kangal-update, kangal-vault, kangal-walls |
| [skrifa](https://github.com/googlefonts/fontations) | 0.44.0 | MIT OR Apache-2.0 | kangal-sketch |
| [ureq](https://github.com/algesten/ureq) | 3.5.2 | MIT OR Apache-2.0 | kangal-net |
| [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) | 0.2.130 | MIT OR Apache-2.0 | kangal-net |
| [wasm-bindgen-futures](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures) | 0.4.80 | MIT OR Apache-2.0 | kangal-app, kangal-net |
| [web-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys) | 0.3.107 | MIT OR Apache-2.0 | kangal-net |
| [wgpu](https://github.com/gfx-rs/wgpu) | 30.0.2 | MIT OR Apache-2.0 | kangal-card |
| [windows-native-keyring-store](https://github.com/open-source-cooperative/windows-native-keyring-store.git) | 1.1.0 | MIT OR Apache-2.0 | kangal-net |
| [windows-sys](https://github.com/microsoft/windows-rs) | 0.61.2 | MIT OR Apache-2.0 | kangal-simjob |
