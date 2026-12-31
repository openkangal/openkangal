# Bundled fonts

The UI draws all text with the fonts in this folder (`src/fonts.rs`). egui's own
default fonts (Ubuntu-Light, Hack, Noto Emoji) are not compiled in: the
`default_fonts` feature of egui / eframe is off.

| File | Font | Licence | Used for |
|------|------|---------|----------|
| `Roboto-Regular.ttf` | Roboto Regular, version 2.138 (2017-05-25 build) | Apache License 2.0, text in `LICENSE-Roboto.txt` | Proportional and monospace family; embedded as a subset in PDF drawings (`crates/kangal-exchange/src/export/pdf.rs`) |

Source: `roboto-unhinted.zip` of the release v2.138 of the repository
`googlefonts/roboto-2` (the last Apache-2.0 release of Roboto; Roboto 3 and the
copies in `google/fonts` are under the SIL OFL and are **not** used):

- https://github.com/googlefonts/roboto-2/releases/download/v2.138/roboto-unhinted.zip
- tag `v2.138` = commit `0e11861ecb9e6ce4336f47b556f3d12ba72c3f46`
- `Roboto-Regular.ttf` SHA-256 `f3edb8058e523f5612bfd99d0745e661568ad85e1b6217bc62f786fabae624c6`
- `LICENSE` of the archive (Apache License 2.0) is `LICENSE-Roboto.txt`

Apache License 2.0 allows the font to be embedded in the PDF files OpenKangal
writes and shipped with the AGPL program; the PDF writer embeds only the glyphs a
drawing uses, unchanged, and the subset keeps the font's own name records out
(only the outline and metric tables are copied). `kangal-core` reads the same file
(`include_bytes!` of this folder), so there is one copy of the font in the repo.

The application has no real use for a monospace face (formula cells, a few help
snippets), so the monospace family reuses Roboto. Hack (MIT with the Bitstream Vera
terms) and Roboto Mono (now OFL) were therefore not added.

Every character of every registered UI text, in both languages, and of the
literals the code draws is checked against the font by the test
`fonts::tests::the_bundled_font_has_every_character_the_ui_draws`.
