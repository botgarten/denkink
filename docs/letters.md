# Letters of all languages, as strokes

An investigation of 1 January 2027 on an M1 Max. The trial is in the branch `letters` and is not finished code.

**In short:** it works. Rune finds the fonts and sets the lines, and we work out the middle of each letter's lines. That gives strokes of
a pen like all others: no new kind of thing in the renderer, and one sees them without having the font.

## How

1. Our own letters stay: Latin, Cyrillic, symbols.
2. For all others `rune-text` chooses a font of the system, joins and orders the letters, and breaks the lines, also from right to left.
3. `rune-font` gives the outline of each glyph. It is painted on a grid of 256 cells, thinned to its middle, and the net that is left
   becomes lines: corners get their point back, ends reach as far as before, and lines that go on straight are one stroke.
4. The lines become curves with few points, as thick as the font has them but never thicker than ours.

Filled outlines were the other way. They need areas with holes, which we do not have, and look like print beside our letters.

## What was measured

5,095 characters of 17 scripts. Noted: more than 2 % of the glyph has no line near it, or more than 1 % of the lines are beside it.

| | Characters | Noted | Strokes each | Points each |
|---|---|---|---|---|
| Chinese | 2,986 | 21, at most 4 % missing | 14.0 | 42 |
| Korean | 1,016 | 0 | 8.0 | 25 |
| Japanese kana | 182 | 1 | 3.4 | 13 |
| 14 others | 911 | 18, at most 9 % missing | 1.5 to 4.3 | 7 to 20 |

- 2 to 4 ms for a new character, once. Then it is known.
- 1,020 Chinese letters in the app: 7,100 strokes, 416 kB in the file (Latin: 1,340 strokes, 27 kB), put in within 124 ms the first time.
- The search finds 11 of 12 queries in eleven languages as it is. Only hiragana does not find katakana.
- All 269 tests of the core that are not left out on purpose pass with the trial. Shell, phone, Linux and Windows were not tried.

The numbers say that lines are where they belong, not that they look good. Somebody who reads the language has to look at each script.

## What has to be solved

1. **Shared drawings with older versions.** `letters_in` works out how many strokes a text has, and `Merge::leftovers` takes away what is
   too much. With another font or an older version that is another number, so by the code letters could be deleted. Not tried. The number has to
   be kept with the text, and devices have to say that they know it, as they do for writing together.
2. **Writing.** `Layout` has to be made of whole lines and not of single letters, or Hebrew runs the wrong way. Cursor and marking from Rune.
   Typing with an input method has to be tried for Chinese and Japanese.
3. **Fonts that Rune cannot outline.** PingFang on the Mac gives nothing, Hiragino Sans GB does. Each system needs such a list, and a check
   that falls back to another font if nothing comes.
4. **Small faults:** slight bends near ends, and short lines that are pruned although they belong there (葱).
5. **PDF.** The letters are lines there. An unseen text above them makes it possible to search and copy. Not tried.
6. **Licenses.** Whether shapes that come from the fonts of Apple may be kept in drawings has to be read up. Noto is free to use.

## Our own letters

л and Л have a kink, м is too wide, and there is no kerning. ґ, є and the letters of Serbian and Kazakh are missing; the way above
fills them in at once.
