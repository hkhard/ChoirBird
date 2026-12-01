# Hairpins and slurs (synthetic, LIB-10)

Our own drawing, no copyrighted music: `gen.py` writes `source.musicxml`
(scale fragments; every 4 bars a crescendo bar, a diminuendo bar, a slurred
bar and a plain bar). `page.png` is that file engraved with Verovio
(`app/ui` node_modules) and rasterised with `qlmanage -t -s 2000`; the right
edge is cut off by the square thumbnail.

Used by `lib_10_hairpin_fixture_keeps_slurs_and_erases_wedges`
(`crates/homr/tests/page_end_to_end.rs`).
