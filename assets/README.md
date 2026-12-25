# Artwork

| Folder | Holds |
|---|---|
| `icon/` | The logo in every size and format, and `file-types.png`, a sheet with all file icons. The names of the dark ones end in `-dark` |
| `icon/v1/` | The logo of version 1. Kept for the record, used nowhere |
| `branding/` | The logo for documents such as the README, and `social-preview.png`, the card for shared links. GitHub takes it under *Settings → General → Social preview* |
| `screenshots/` | Pictures of the app |

The logo and the icons are drawn by [`tools/icons`](../tools/icons). Change the drawing there and
run `cargo run -p nsp-icons`, which writes the files here again. How to use them is in the
[brand guidelines](../docs/BRAND_GUIDELINES.md).
