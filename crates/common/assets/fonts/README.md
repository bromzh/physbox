# Font fallbacks

The original UI fonts remain first in the egui fallback chains. These unmodified fonts supply missing Latin, combining and mathematical glyphs in both proportional and monospace labels, including hbar. Formulas use the existing RaTeX/KaTeX bitmap renderer independently of these fallbacks.

- Noto Sans Regular: https://github.com/notofonts/noto-fonts/blob/main/hinted/ttf/NotoSans/NotoSans-Regular.ttf — license: OFL-NotoSans.txt.
- Noto Sans Math Regular: https://github.com/google/fonts/blob/main/ofl/notosansmath/NotoSansMath-Regular.ttf — license: OFL-NotoSansMath.txt.

Both fonts use SIL Open Font License 1.1; retain the adjacent notices when distributing the fonts.
