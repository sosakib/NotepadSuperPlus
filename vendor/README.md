# Changed libraries

`egui-wgpu` 0.38.1 (MIT or Apache 2.0) from <https://github.com/emilk/egui>, with two changes:

* When Windows has no graphics card, it draws with a shader that doesn't use a sampler. One layer
  over a small window takes about 3.5 ms that way instead of 100 ms. This matters in virtual
  machines and on remote desktops.
* A shape can ask for the picture below it (`BackdropCallback`). Glass needs this to blur and bend
  what is behind it. The painter then draws into a texture of its own and copies it to the window
  at the end. Frames without such a shape are drawn as before.

Every changed place is marked with `Notepad Super Plus`. To see them all, compare the folder with
the published version. When a newer `egui` solves both, delete the folder and the
`[patch.crates-io]` section in the main `Cargo.toml`.
