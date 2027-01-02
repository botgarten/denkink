# Letters of all languages, as strokes

Every letter in Denkink is made of strokes of a pen, like everything else that is drawn. That holds for all scripts, and it is why a text can
be bent, wound into a spiral, and stays sharp however near one goes.

## Where the strokes come from

- **Latin, Cyrillic and symbols are our own** ([font.rs](../app/core/src/font.rs)). Cyrillic has all letters for Ukrainian and Serbian, too, and
  pairs such as "To" and "Гд" move closer together.
- **For all others the system has a font** ([letters.rs](../app/core/src/letters.rs)). Rune chooses it, joins and orders the letters, and breaks
  the lines, also from right to left. What the font has is an outline, and we work out the middle of its lines
  ([middle.rs](../app/core/src/middle.rs)):
  1. The outline is painted on a grid of 256 cells and thinned to its middle.
  2. Corners get their point back, ends reach as far as before, and lines that go on straight are one stroke. What only leads into the corner
     of an end is taken away, but a short bar across a line stays, as in ғ and ƚ.
  3. Where much of the letter is still without any stroke, as at the beak of ก, the nearest one goes there, or a short one is added.
  4. The strokes become curves with few points, as thick as the font has them but never thicker than ours.
- **Without the font one still sees everything,** because the strokes are in the drawing. Nothing changes until somebody writes in the text.
  Then it is set anew in the font that is there, and undo brings the other one back.

A new character takes 2 to 4 ms, once. 1,020 Chinese letters are 7,100 strokes and 416 kB in the file. As many Latin ones are 1,340 strokes and 27 kB.

A test goes through 2,614 Chinese characters, 1,016 Korean ones, kana and 14 more scripts. It fails where more than 12 % of a letter has no stroke near
it, or more than 6 % of the strokes are beside it. On the Mac two of these have a little wrong, 萁 and দ, with 2 % and 4 % beside the
letter. With `EVERY_SCRIPT=1` it also fails if the computer has no font for one of them. This says that strokes are where they belong, not that they look good.

## Writing

- **A part of a text can have its own color.** Pull over it, or click twice for a word and three times for a line; shift extends it. Then a color is only for
  that. Without anything marked it is for the whole text, and another size is always for all of it. On the phone two taps mark a word, and a finger takes either end of it
  farther. It works in texts, in bent ones, and on cards, and for everybody who writes in the same text.
- What is written in a colored part has its color, too. Nothing about it is in the file besides the letters, each of which is a stroke with a color, so older
  versions show the same. If one of them writes in such a text, all of it becomes one color. See [inks.rs](../app/core/src/board/inks.rs).
- Two clicks on a text put the caret there, with the hand, the selection, the arrow and the brush. The dots that the brush has drawn with that are gone again. Who
  pulls after the first click moves the text. Only the eraser erases.
- Right to left the right edge stays where it is, and the text grows to the left. On cards such texts are at the right.
- The caret, and lines below what is marked, follow letters of both directions in one line, and bent texts as well.
- Words that an input method is still at are shown on the canvas.

## Bending

- **With the hand:** over a text it shows its corners and the middles of its edges. A corner moves alone, the middle of an edge bends it, and the
  rest of an edge moves all of it. Inside, the hand moves the text as before. The letters fill what is there.
- **Freely by its dots:** one press puts the text on a straight line, or keeps the line that it has, and gives one the hand. Each dot goes wherever it
  is pulled, and what was bent before stays as it is. Nearer to the text there are more dots. Two clicks, and one writes again.
- **With one press** while one writes, and one goes on writing: on an arc, on a wave, in a circle, in a spiral, straight again. On the phone these buttons are there when a
  text is chosen. If one line is chosen with a text, it goes along that. Each of these has dots for the hand afterwards. What is given a form while the middle of its text is
  out of sight comes to the middle of the screen.
- **The dots on a line are on the text,** wherever the points of the line are, and evenly. What is pulled stays at the pointer, and what is near it follows. The
  text begins where it did, and its end comes along the line as far as it takes, so no dot is ever beside the text. Only when there are no letters left to reach the pointer
  does all of it come along. What is left of a drawn line is for what is still written. Corners become as round as letters need it.
- **It stays a text.** It can be found, and whoever writes in it writes in its form. A block that is only stretched or askew grows with its text.
- Lines do not become thicker where a text is stretched.

[bent.rs](../app/core/src/bent.rs) says where each place of a plain text goes, and [bending.rs](../app/core/src/board/bending.rs) is what the hand does.

While the hand is at it, the text is drawn from short straight lines that are made anew for every frame, and its strokes wait, unseen. They are made once, when one lets go,
beside the frames. Until they are there, everything is as if the text was still in the hand, and it is seen where it was let go. See
[settling.rs](../app/core/src/board/settling.rs). That is so for everything of more than 1,200 strokes that is moved.
Others in a shared drawing see how it bends, up to eight times a second, and less often if it is long. Texts with emojis are laid out in every frame as before. Milliseconds for a frame on an M1 Max at 3456 × 2234,
the slowest of 120:

| Letters | 1,000 | 4,000 | 12,000 |
|---|---|---|---|
| Looking around | 0.5 | 1.2 | 1.3 |
| Bending a corner | 1.4 | 2.3 | 3.3 |
| Moving it | 1.1 | 1.3 | 2.8 |
| Pulling a dot of a wave | 1.7 | 2.6 | 7.1 |
| Pulling a dot of a spiral | 1.4 | 1.5 | 1.6 |
| Writing at its end | 1.2 | 1.1 | 1.9 |
| After letting go of a corner | 2.1 | 4.6 | 8.2 |
| After moving it | 2.3 | 4.2 | 8.3 |
| After letting go of a wave | 1.8 | 4.2 | 8.0 |
| After letting go of a spiral | 2.8 | 4.5 | 9.1 |
| Taking a corner back | 2.8 | 5.6 | 9.0 |
| Taking a spiral back | 1.8 | 4.4 | 13 |

The last six rows are the best of four runs, because other programs used the GPU as well. In single runs with 12,000 letters, the slowest frame after letting go
took up to 14 ms, and up to 19 ms when the same was done again and again.

Whoever writes only has laid out anew what comes after the change, from the last word before it on. That holds for our own letters, in plain texts and on lines. In a block that is
bent, in a spiral and in other scripts, all of it is laid out anew.

[fluid.rs](../app/core/src/trial/fluid.rs) measures that: `cargo test --release -p denkink-core --lib how_fluid -- --ignored --nocapture`.

## Agents

Those who think along and those at the table can do that, too, see [styling.rs](../app/core/src/board/styling.rs) and [agents.md](agents.md).

## Spirals without an end

Letters become smaller with each turn. They would soon be smaller than the numbers of one depth can tell, so each letter lies at the depth of its own size, like something
that was drawn there. One can go in as with everything else. Whoever goes in farther than an open text can follow, has ended it with that.

- Around the middle no number is exact enough to turn all letters at once. So whoever turns a spiral, makes it larger or copies it, gets it laid out again around its middle.
- A very long text shrinks more slowly, so that its last letter is at most 2^95 times smaller than the first one.

## Finding

- The search takes hiragana for katakana, wide letters for plain ones, and leaves out the signs for vowels in Arabic and Hebrew, as most people do.
- A PDF or SVG has the words above the strokes, unseen. So they can be found and copied. Tried with two readers for PDF, in German, Russian, Japanese, Hebrew, Arabic and Hindi.

## Files and older versions

- A text says how many strokes it has if others may count another number, and how it is bent. Only drawings with such texts are written as version 6, which versions up to
  0.2.1 cannot open. All others stay as they were.
- **In a shared drawing** older versions would take letters away that they do not count. So devices say that they know this, and the others get such texts as strokes that
  say nothing: they see them, and can move and erase them. If they do, it is no longer a text for anybody.

## What is open

- Somebody who reads the language has to look at each script.
- On Windows the test goes through the fonts that are there, on Linux through Noto, and nobody has looked at the letters. On Android neither was done. Rune chooses them as on the Mac. Where a font has no outlines, as PingFang on the Mac, another one is taken.
- **Fonts of the system and their licenses,** read up in January 2027, by nobody who is a lawyer. Denkink brings none of these fonts along, and a drawing has no
  font in it, only strokes that we work out from the letters that somebody has written. For Noto its license (OFL) says that such drawings are free. The license of macOS lets one
  display and print with its fonts, and embed them as far as each font allows. Neither it nor what Microsoft writes about the fonts of Windows says anything about strokes
  that are made from them. So nothing forbids it by name, and nothing allows it by name either.
  Some fonts of macOS say that they are only for looking and printing. For Arabic, Hindi, Bengali, Tamil and Telugu we take others that are good as well. For some
  more scripts of India, for Sinhala and for Lao it is still one of those.
- Small bends near the ends of some letters.
