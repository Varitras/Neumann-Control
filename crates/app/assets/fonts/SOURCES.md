# Embedded fonts

Inter is licensed under the SIL Open Font License 1.1; the licence text sits next to the fonts.
The fonts are unmodified copies of the files in the official release archive.

## Inter 4.1

- Archive: https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip
- Archive SHA-256: `9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e`
- Licence: `OFL-Inter.txt` (archive file `LICENSE.txt`, SHA-256 `262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a`)

| File | Archive path | SHA-256 |
|---|---|---|
| `Inter-Regular.ttf` | `extras/ttf/Inter-Regular.ttf` | `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82` |
| `Inter-SemiBold.ttf` | `extras/ttf/Inter-SemiBold.ttf` | `78a843fade9d4612a5567302fb595b56976eb5fcebf4fea5a5912d638bafcde3` |

egui's default fonts (crate `epaint_default_fonts`) stay behind Inter as the fallback for
symbols and emoji; their licences are listed with the Rust crates.

## Tabler Icons 3.55.0 (subset)

The symbols on buttons come from Tabler Icons (MIT, `TablerIcons-MIT.txt`), reduced to the
glyphs the app uses. Unlike Inter, the shipped file is not the original but a subset of it.

- Package: `@tabler/icons-webfont` 3.55.0, file `dist/fonts/tabler-icons.ttf`
  (SHA-256 `12a15a4e4eb567c55b8be0699b89b388725d6345c0e9e1b0aaf70d4e6b22e445`)
- Subset with fontTools: `pyftsubset tabler-icons.ttf --unicodes=<the codepoints of
  crates/app/src/ui_kit/icons.rs> --layout-features='' --no-hinting`
- `TablerIcons-subset.ttf` SHA-256 `583d5a4a41f572dc23ab691005e9f94b21e24397584e5be25cd5f00e88052e65`

Rebuild the subset when the list in `icons.rs` changes; a test checks that every symbol there
has its glyph.
