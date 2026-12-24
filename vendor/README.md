# Changed libraries

`egui-wgpu` 0.38.1 (MIT or Apache 2.0) from <https://github.com/emilk/egui>, with one change: when
Windows has no graphics card, it draws with a shader that doesn't use a sampler. One layer over a
small window takes about 3.5 ms that way instead of 100 ms. This matters in virtual machines and
on remote desktops.

Every changed place is marked with `Notepad Super Plus`. To see them all, compare the folder with
the published version. When a newer `egui` solves this, delete the folder and the
`[patch.crates-io]` section in the main `Cargo.toml`.
