//! Letters made of single strokes with round ends, like the ones drawn by hand. So a text is sharp at
//! any zoom, and everything that works for strokes works for it.
//!
//! Numbers are hundredths of the letters' height, y goes up from the line they stand on. m: starts a
//! stroke, l: a straight line, h and v: a quarter of an ellipse that begins horizontally or vertically,
//! c: a Bezier curve, o: a whole ellipse (middle and radii).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use unicode_segmentation::UnicodeSegmentation as _;

type P = [f64; 2];

/// Of a stroke, for letters of height 1.
pub const WIDTH: f64 = 0.075;
pub const LINE: f64 = 1.4;
/// Beside each letter, and between words.
const BESIDE: f64 = 0.057;
const SPACE: f64 = 0.3;
/// A quarter of a circle as a Bezier curve.
const ROUND: f64 = 0.5523;

const LETTERS: &str = "\
a|o 22 25 20 25 m 42 50 l 42 0
b|m 2 72 l 2 0 o 22 25 20 25
c|m 38 37 v 22 50 h 2 25 v 22 0 h 38 13
d|o 22 25 20 25 m 42 72 l 42 0
e|m 3 26 l 41 26 v 22 50 h 2 25 v 22 0 h 38 12
f|m 30 71 h 12 56 l 12 0 m 0 48 l 26 48
g|o 22 25 20 25 m 42 50 l 42 -5 v 22 -21 h 5 -13
h|m 2 72 l 2 0 m 2 28 v 20 50 h 37 30 l 37 0
i|m 2 50 l 2 0 m 2 68 l 2 69
j|m 10 50 l 10 -8 v -3 -20 m 10 68 l 10 69
k|m 2 72 l 2 0 m 32 50 l 2 21 m 13 31 l 35 0
l|m 2 72 l 2 11 v 12 0
m|m 2 50 l 2 0 m 2 30 v 17 50 h 31 31 l 31 0 m 31 31 v 46 50 h 60 31 l 60 0
n|m 2 50 l 2 0 m 2 28 v 20 50 h 37 30 l 37 0
o|o 22 25 20 25
p|m 2 50 l 2 -21 o 22 25 20 25
q|m 42 50 l 42 -21 o 22 25 20 25
r|m 2 50 l 2 0 m 2 27 v 22 49
s|m 31 40 v 17 50 h 3 38 v 17 26 h 32 13 v 17 0 h 2 10
t|m 12 66 l 12 12 v 24 0 l 27 0 m 0 48 l 27 48
u|m 2 50 l 2 20 v 19 0 h 37 22 m 37 50 l 37 0
v|m 0 50 l 18 0 l 36 50
w|m 0 50 l 14 0 l 28 44 l 42 0 l 56 50
x|m 1 50 l 33 0 m 33 50 l 1 0
y|m 0 50 l 18 2 m 36 50 l 15 -11 c 12 -18 8 -21 1 -20
z|m 2 50 l 33 50 l 1 0 l 34 0
ß|m 2 0 l 2 54 v 18 72 h 33 57 v 20 42 h 37 20 v 20 0 l 14 1
A|m 0 0 l 27 70 l 54 0 m 9 23 l 45 23
B|m 3 0 l 3 70 l 24 70 h 42 53 v 24 37 l 3 37 m 24 37 h 47 18 v 26 0 l 3 0
C|m 58 55 v 34 71 h 2 35 v 34 -1 h 58 15
D|m 3 0 l 3 70 l 22 70 h 54 35 v 22 0 l 3 0
E|m 40 70 l 3 70 l 3 0 l 41 0 m 3 37 l 36 37
F|m 40 70 l 3 70 l 3 0 m 3 36 l 35 36
G|m 59 56 v 35 71 h 2 35 v 35 -1 h 61 26 l 61 32 l 37 32
H|m 3 70 l 3 0 m 50 70 l 50 0 m 3 37 l 50 37
I|m 3 70 l 3 0
J|m 30 70 l 30 18 v 15 0 h 1 12
K|m 3 70 l 3 0 m 45 70 l 3 28 m 18 43 l 48 0
L|m 3 70 l 3 0 l 38 0
M|m 3 0 l 3 70 l 32 22 l 61 70 l 61 0
N|m 3 0 l 3 70 l 50 0 l 50 70
O|o 35 35 33 36
P|m 3 0 l 3 70 l 25 70 h 44 51 v 25 32 l 3 32
Q|o 35 35 33 36 m 44 16 l 66 -6
R|m 3 0 l 3 70 l 25 70 h 44 51 v 25 32 l 3 32 m 25 32 l 46 0
S|m 43 57 v 24 71 h 4 54 v 23 37 h 46 18 v 24 -1 h 2 14
T|m 0 70 l 48 70 m 24 70 l 24 0
U|m 3 70 l 3 25 v 26 -1 h 49 25 l 49 70
V|m 0 70 l 26 0 l 52 70
W|m 0 70 l 19 0 l 39 64 l 59 0 l 78 70
X|m 2 70 l 47 0 m 46 70 l 1 0
Y|m 0 70 l 24 34 l 48 70 m 24 34 l 24 0
Z|m 2 70 l 45 70 l 1 0 l 47 0
ẞ|m 3 0 l 3 48 v 24 71 l 43 71 l 25 44 h 46 20 v 27 0 l 18 0
0|o 22 35 20 36
1|m 8 57 l 25 70 l 25 0
2|m 4 53 v 22 71 h 39 53 c 39 40 25 28 2 0 l 42 0
3|m 4 58 v 20 71 h 37 54 v 19 38 l 14 38 m 19 38 h 41 18 v 20 -1 h 2 13
4|m 30 0 l 30 70 l 1 19 l 42 19
5|m 37 70 l 9 70 l 6 40 c 10 44 15 46 21 46 h 41 23 v 20 -1 h 2 12
6|m 37 62 v 24 71 c 9 71 3 48 3 22 o 22 22 19 23
7|m 2 70 l 41 70 l 15 0
8|o 22 54 17 17 o 22 18 20 19
9|o 22 48 19 23 m 41 48 c 41 22 35 -1 20 -1 h 7 8
.|m 3 0 l 3 1
,|m 5 2 l 0 -12
:|m 3 0 l 3 1 m 3 41 l 3 42
;|m 5 2 l 0 -12 m 5 41 l 5 42
!|m 3 70 l 3 21 m 3 0 l 3 1
?|m 2 56 v 18 71 h 35 54 c 35 38 18 38 18 21 m 18 0 l 18 1
¡|m 3 49 l 3 0 m 3 69 l 3 70
¿|m 35 14 v 19 -1 h 2 16 c 2 32 19 32 19 49 m 19 69 l 19 70
'|m 3 71 l 3 53
\"|m 3 71 l 3 53 m 15 71 l 15 53
‘|m 6 71 l 1 56
’|m 6 71 l 1 56
‚|m 6 3 l 1 -12
“|m 6 71 l 1 56 m 18 71 l 13 56
”|m 6 71 l 1 56 m 18 71 l 13 56
„|m 6 3 l 1 -12 m 18 3 l 13 -12
«|m 16 42 l 2 25 l 16 8 m 34 42 l 20 25 l 34 8
»|m 2 42 l 16 25 l 2 8 m 20 42 l 34 25 l 20 8
‹|m 16 42 l 2 25 l 16 8
›|m 2 42 l 16 25 l 2 8
(|m 14 76 c -2 50 -2 14 14 -12
)|m 2 76 c 18 50 18 14 2 -12
[|m 14 76 l 3 76 l 3 -12 l 14 -12
]|m 2 76 l 13 76 l 13 -12 l 2 -12
{|m 18 76 h 9 66 l 9 42 v 1 32 h 9 22 l 9 -2 v 18 -12
}|m 2 76 h 11 66 l 11 42 v 19 32 h 11 22 l 11 -2 v 2 -12
/|m 0 -8 l 28 76
\\|m 0 76 l 28 -8
||m 3 78 l 3 -14
-|m 2 27 l 24 27
–|m 2 27 l 44 27
—|m 2 27 l 72 27
_|m 0 -10 l 44 -10
+|m 2 31 l 42 31 m 22 51 l 22 11
=|m 2 40 l 42 40 m 2 22 l 42 22
<|m 40 50 l 3 31 l 40 12
>|m 3 50 l 40 31 l 3 12
≤|m 40 58 l 3 40 l 40 22 m 3 8 l 40 8
≥|m 3 58 l 40 40 l 3 22 m 3 8 l 40 8
≠|m 2 40 l 42 40 m 2 22 l 42 22 m 32 54 l 12 8
≈|m 2 38 c 14 50 28 30 42 42 m 2 20 c 14 32 28 12 42 24
±|m 2 38 l 42 38 m 22 58 l 22 18 m 2 4 l 42 4
×|m 5 46 l 37 14 m 37 46 l 5 14
÷|m 2 31 l 42 31 m 22 49 l 22 50 m 22 12 l 22 13
·|m 3 30 l 3 31
•|o 10 30 5 5 o 10 30 2 2
*|m 15 71 l 15 41 m 2 63 l 28 49 m 28 63 l 2 49
#|m 16 70 l 8 0 m 38 70 l 30 0 m 2 48 l 46 48 m 0 22 l 44 22
%|o 12 55 11 15 m 56 70 l 10 0 o 54 15 11 15
&|m 50 0 l 12 47 c 4 58 10 71 21 71 c 34 71 38 56 27 48 l 14 39 c -4 27 1 -1 20 -1 c 36 -1 46 14 48 34
@|o 38 27 13 15 m 51 42 l 51 18 c 52 8 72 10 72 32 v 38 64 h 2 27 v 38 -12 l 54 -10
~|m 2 27 c 12 42 28 16 40 32
^|m 2 48 l 16 70 l 30 48
`|m 2 72 l 13 60
´|m 13 72 l 2 60
°|o 11 61 9 10
€|m 50 60 v 34 71 h 10 35 v 34 -1 h 50 10 m 1 43 l 38 43 m 1 28 l 34 28
$|m 41 56 v 23 66 h 4 52 v 22 36 h 43 19 v 23 5 h 2 16 m 23 78 l 23 -8
£|m 42 60 v 28 71 h 14 54 l 14 0 m 2 0 l 44 0 m 2 34 l 34 34
¥|m 0 70 l 24 34 l 48 70 m 24 34 l 24 0 m 8 30 l 40 30 m 8 15 l 40 15
§|m 32 61 v 18 71 h 5 60 c 5 45 34 44 34 29 v 24 19 m 11 48 v 3 37 c 3 22 32 21 32 6 v 18 -5 h 4 5
…|m 3 0 l 3 1 m 23 0 l 23 1 m 43 0 l 43 1
←|m 58 31 l 3 31 m 22 50 l 3 31 l 22 12
→|m 3 31 l 58 31 m 39 50 l 58 31 l 39 12
↑|m 22 0 l 22 66 m 3 47 l 22 66 l 41 47
↓|m 22 66 l 22 0 m 3 19 l 22 0 l 41 19
↔|m 3 31 l 66 31 m 20 48 l 3 31 l 20 14 m 49 48 l 66 31 l 49 14
⇒|m 3 40 l 50 40 m 3 22 l 50 22 m 40 52 l 60 31 l 40 10
✓|m 2 30 l 18 8 l 48 62
✔|m 2 30 l 18 8 l 48 62
✗|m 3 56 l 41 8 m 41 56 l 3 8
☐|m 3 0 l 3 54 l 57 54 l 57 0 l 3 0
☑|m 3 0 l 3 54 l 57 54 l 57 0 l 3 0 m 15 28 l 26 14 l 46 42
★|m 32 70 l 41 45 l 66 45 l 46 29 l 53 3 l 32 18 l 11 3 l 18 29 l -2 45 l 23 45 l 32 70
☆|m 32 70 l 41 45 l 66 45 l 46 29 l 53 3 l 32 18 l 11 3 l 18 29 l -2 45 l 23 45 l 32 70
♥|m 32 2 l 6 32 c -8 50 18 74 32 50 c 46 74 72 50 58 32 l 32 2
µ|m 2 50 l 2 -21 m 2 20 v 19 0 h 37 22 m 37 50 l 37 0
π|m 0 49 l 46 49 m 12 49 l 10 0 m 34 49 l 34 10 v 43 0
Ω|m 2 0 l 20 0 l 20 8 c -6 24 0 71 34 71 c 68 71 74 24 48 8 l 48 0 l 66 0
∆|m 1 0 l 28 68 l 55 0 l 1 0
Σ|m 44 70 l 4 70 l 28 36 l 3 0 l 45 0
√|m 0 34 l 8 38 l 20 0 l 38 74 l 56 74
∞|m 35 30 c 22 52 2 48 2 30 c 2 12 22 8 35 30 c 48 52 68 48 68 30 c 68 12 48 8 35 30
æ|o 22 25 20 25 m 42 26 l 80 26 v 61 50 h 42 25 v 61 0 h 77 12
Æ|m 0 0 l 36 70 l 78 70 m 42 70 l 42 0 l 79 0 m 42 37 l 73 37 m 12 23 l 42 23
œ|o 22 25 20 25 m 42 26 l 80 26 v 61 50 h 42 25 v 61 0 h 77 12
Œ|m 80 70 l 34 70 h 2 35 v 34 0 l 81 0 m 42 70 l 42 0 m 42 37 l 75 37
ø|o 22 25 20 25 m 40 56 l 4 -6
Ø|o 35 35 33 36 m 62 76 l 8 -6
ð|o 22 23 20 23 m 42 23 c 42 50 28 66 12 72 m 10 56 l 34 66
þ|m 2 72 l 2 -21 o 22 25 20 25
ł|m 9 72 l 9 11 v 19 0 m 0 32 l 19 44
Ł|m 9 70 l 9 0 l 44 0 m 0 28 l 24 42
đ|o 22 25 20 25 m 42 72 l 42 0 m 24 62 l 50 62
ı|m 2 50 l 2 0
б|o 22 24 20 24 m 2 24 c 2 56 12 62 38 70
в|m 2 0 l 2 50 l 20 50 h 33 38 v 20 27 l 2 27 m 20 27 h 37 13 v 20 0 l 2 0
г|m 2 0 l 2 50 l 27 50
ґ|m 2 0 l 2 50 l 27 50 l 27 62
д|m 0 -13 l 0 0 l 44 0 l 44 -13 m 6 0 c 11 9 13 26 14 50 l 37 50 l 37 0
ж|m 29 50 l 29 0 m 2 50 l 25 25 l 0 0 m 56 50 l 33 25 l 58 0 m 25 25 l 33 25
з|m 2 41 v 17 50 h 31 38 v 17 27 l 11 27 m 17 27 h 34 13 v 17 0 h 1 10
и|m 2 50 l 2 0 l 37 50 l 37 0
к|m 2 50 l 2 0 m 32 50 l 6 25 l 35 0 m 2 25 l 6 25
л|m 0 0 c 9 1 11 14 12 50 l 37 50 l 37 0
м|m 2 0 l 2 50 l 22 11 l 42 50 l 42 0
н|m 2 50 l 2 0 m 37 50 l 37 0 m 2 26 l 37 26
п|m 2 0 l 2 50 l 37 50 l 37 0
т|m 0 50 l 36 50 m 18 50 l 18 0
ф|o 28 25 26 25 m 28 72 l 28 -21
ц|m 2 50 l 2 0 l 42 0 l 42 -13 m 36 50 l 36 0
ч|m 2 50 l 2 37 c 2 25 8 20 18 20 c 25 20 30 22 35 25 m 35 50 l 35 0
ш|m 2 50 l 2 0 l 56 0 l 56 50 m 29 50 l 29 0
щ|m 2 50 l 2 0 l 62 0 l 62 -13 m 29 50 l 29 0 m 56 50 l 56 0
ъ|m 0 50 l 11 50 l 11 0 l 28 0 h 44 15 v 28 30 l 11 30
ы|m 2 50 l 2 0 l 18 0 h 34 15 v 18 30 l 2 30 m 50 50 l 50 0
ь|m 2 50 l 2 0 l 19 0 h 36 15 v 19 30 l 2 30
э|m 2 41 v 17 50 h 37 25 v 17 0 h 1 11 m 14 26 l 37 26
є|m 38 39 v 22 50 h 2 25 v 22 0 h 38 11 m 2 26 l 26 26
ђ|m 2 72 l 2 0 m 0 61 l 24 61 m 2 28 v 20 50 h 37 30 l 37 -6 v 24 -20 l 20 -20
ћ|m 2 72 l 2 0 m 0 61 l 24 61 m 2 28 v 20 50 h 37 30 l 37 0
љ|m 0 0 c 9 1 11 14 12 50 l 34 50 l 34 0 l 47 0 h 62 15 v 47 30 l 34 30
њ|m 2 50 l 2 0 m 2 28 l 33 28 m 33 50 l 33 0 l 47 0 h 62 14 v 47 28 l 33 28
џ|m 2 50 l 2 0 l 37 0 l 37 50 m 20 0 l 20 -13
ю|m 2 50 l 2 0 m 2 26 l 15 26 o 36 25 20 25
я|m 36 0 l 36 50 l 18 50 h 3 36 v 18 22 l 36 22 m 18 22 l 1 0
Б|m 40 70 l 3 70 l 3 0 l 25 0 h 46 20 v 25 40 l 3 40
Г|m 3 0 l 3 70 l 38 70
Ґ|m 3 0 l 3 70 l 38 70 l 38 84
Є|m 54 57 v 33 71 h 2 35 v 33 -1 h 55 15 m 2 36 l 36 36
Ђ|m 0 70 l 46 70 m 17 70 l 17 0 m 17 36 v 36 44 h 54 24 v 38 0
Ћ|m 0 70 l 46 70 m 17 70 l 17 0 m 17 36 v 36 44 h 54 26 l 54 0
Љ|m 0 0 c 11 1 14 18 16 70 l 44 70 l 44 0 l 62 0 h 82 20 v 62 40 l 44 40
Њ|m 3 70 l 3 0 m 3 38 l 44 38 m 44 70 l 44 0 l 62 0 h 82 19 v 62 38 l 44 38
Џ|m 3 70 l 3 0 l 50 0 l 50 70 m 27 0 l 27 -15
Д|m 0 -15 l 0 0 l 58 0 l 58 -15 m 7 0 c 14 12 17 36 18 70 l 50 70 l 50 0
Ж|m 40 70 l 40 0 m 3 70 l 34 36 l 0 0 m 77 70 l 46 36 l 80 0 m 34 36 l 46 36
З|m 3 58 v 22 71 h 40 54 v 21 38 l 14 38 m 21 38 h 44 19 v 22 -1 h 1 13
И|m 3 70 l 3 0 l 50 70 l 50 0
Л|m 0 0 c 11 1 14 18 16 70 l 50 70 l 50 0
П|m 3 0 l 3 70 l 50 70 l 50 0
У|m 0 70 l 25 24 m 48 70 l 20 9 v 5 0
Ф|o 37 36 35 25 m 37 74 l 37 -4
Ц|m 3 70 l 3 0 l 56 0 l 56 -15 m 48 70 l 48 0
Ч|m 3 70 l 3 48 v 22 29 l 46 33 m 46 70 l 46 0
Ш|m 3 70 l 3 0 l 75 0 l 75 70 m 39 70 l 39 0
Щ|m 3 70 l 3 0 l 82 0 l 82 -15 m 39 70 l 39 0 m 75 70 l 75 0
Ъ|m 0 70 l 14 70 l 14 0 l 36 0 h 56 20 v 36 40 l 14 40
Ы|m 3 70 l 3 0 l 24 0 h 44 20 v 24 40 l 3 40 m 62 70 l 62 0
Ь|m 3 70 l 3 0 l 25 0 h 46 20 v 25 40 l 3 40
Э|m 3 57 v 24 71 h 55 35 v 24 -1 h 2 15 m 20 36 l 54 36
Ю|m 3 70 l 3 0 m 3 36 l 18 36 o 49 35 31 36
Я|m 45 0 l 45 70 l 23 70 h 4 51 v 23 32 l 45 32 m 23 32 l 2 0";

/// Look like others.
const SAME: &str = "аaеeоoрpсcуyхxіiјjѕsАAВBЕEІIЈJКKМMНHОOРPСCТTХXΑAΒBΕEνvοo−-‐-‑-′'″\"✕✗☒✗♡♥";

/// Accent, then every letter with it and without.
const ACCENTS: [(&str, &str); 10] = [
    ("dots", "äaöoüuëeïıÿyÄAÖOÜUËEÏIёeЁEїı"),
    ("acute", "áaéeíıóoúuýyćcńnśsźzÁAÉEÍIÓOÚUÝYĆCŃNŚSŹZ"),
    ("grave", "àaèeìıòoùuÀAÈEÌIÒOÙU"),
    ("hat", "âaêeîıôoûuÂAÊEÎIÔOÛU"),
    ("tilde", "ãañnõoÃAÑNÕO"),
    ("ring", "åaůuÅAŮU"),
    ("hook", "čcěeňnřršsžzďdťtČCĚEŇNŘRŠSŽZĎDŤTğgĞG"),
    ("tail", "çcşsÇCŞS"),
    ("ogonek", "ąaęeĄAĘE"),
    ("breve", "йиЙИўyЎУ"),
];

fn accent(name: &str) -> &'static str {
    match name {
        "dots" => "m -9 0 l -9 1 m 9 0 l 9 1",
        "acute" => "m -4 -3 l 6 9",
        "grave" => "m 4 -3 l -6 9",
        "hat" => "m -11 -3 l 0 8 l 11 -3",
        "tilde" => "m -12 0 c -5 9 5 -5 12 4",
        "ring" => "o 0 5 6 6",
        "hook" => "m -11 7 l 0 -3 l 11 7",
        "breve" => "m -11 6 c -7 -5 7 -5 11 6",
        "tail" => "m 1 0 l -1 -6 h 5 -12 v -5 -18",
        _ => "m 6 0 h 0 -12 v 9 -17",
    }
}

/// A stroke of a letter: points, and where the curve leaves them to, relative to them, as
/// `Stroke::handles` has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub points: Vec<P>,
    pub handles: Vec<[f64; 4]>,
    /// Not a line but a picture with the points as its corners, from the upper left one on around.
    pub emoji: Option<Box<str>>,
    /// For letters of height 1.
    pub thick: f64,
}

impl Line {
    fn to(&mut self, c1: P, c2: P, p: P) {
        if let (Some(last), Some(h)) = (self.points.last(), self.handles.last_mut()) {
            (h[2], h[3]) = (c1[0] - last[0], c1[1] - last[1]);
        }
        self.points.push(p);
        self.handles.push([c2[0] - p[0], c2[1] - p[1], 0.0, 0.0]);
    }

    fn quarter(&mut self, p: P, across: bool) {
        let Some(&a) = self.points.last() else { return };
        let corner = if across { [p[0], a[1]] } else { [a[0], p[1]] };
        let near = |q: P| [0, 1].map(|i| q[i] + (corner[i] - q[i]) * ROUND);
        self.to(near(a), near(p), p);
    }
}

#[derive(Clone, Debug, Default)]
struct Glyph {
    lines: Vec<Line>,
    /// Left and right edge.
    from: f64,
    to: f64,
}

fn read(path: &str, at: P) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut words = path.split_ascii_whitespace();
    while let Some(word) = words.next() {
        let mut number = || {
            words
                .next()
                .and_then(|w| w.parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        let mut raw = || [number() / 100.0, number() / 100.0];
        let first = raw();
        let put = |p: P| [p[0] + at[0], p[1] + at[1]];
        let p = put(first);
        match (word, lines.last_mut()) {
            ("m", _) => lines.push(Line {
                points: vec![p],
                handles: vec![[0.0; 4]],
                emoji: None,
                thick: WIDTH,
            }),
            ("o", _) => {
                let r = raw();
                let mut l = Line {
                    points: vec![[p[0], p[1] + r[1]]],
                    handles: vec![[0.0; 4]],
                    emoji: None,
                    thick: WIDTH,
                };
                l.quarter([p[0] - r[0], p[1]], true);
                l.quarter([p[0], p[1] - r[1]], false);
                l.quarter([p[0] + r[0], p[1]], true);
                l.quarter([p[0], p[1] + r[1]], false);
                lines.push(l);
            }
            ("l", Some(l)) => l.to(*l.points.last().expect("a start"), p, p),
            ("h", Some(l)) => l.quarter(p, true),
            ("v", Some(l)) => l.quarter(p, false),
            ("c", Some(l)) => {
                let (b, c) = (put(raw()), put(raw()));
                l.to(p, b, c);
            }
            _ => debug_assert!(false, "{path}"),
        }
    }
    lines
}

fn glyphs() -> &'static HashMap<char, Glyph> {
    static ALL: OnceLock<HashMap<char, Glyph>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = HashMap::new();
        let glyph = |lines: Vec<Line>| {
            let x = || lines.iter().flat_map(|l| l.points.iter().map(|p| p[0]));
            let (from, to) = (x().fold(f64::MAX, f64::min), x().fold(f64::MIN, f64::max));
            Glyph { lines, from, to }
        };
        for row in LETTERS.lines() {
            let mut chars = row.chars();
            let Some(c) = chars.next() else { continue };
            let mut g = glyph(read(&chars.as_str()[1..], [0.0; 2]));
            if c.is_ascii_digit() {
                // All as wide as each other, so that columns stand below each other.
                (g.from, g.to) = (0.02, 0.42);
            }
            if c == 'j' {
                // Its tail reaches below the letter before it.
                g.from = 0.05;
            }
            all.insert(c, g);
        }
        let pairs = |s: &str| {
            let c: Vec<char> = s.chars().collect();
            let pairs: Vec<_> = c.as_chunks::<2>().0.to_vec();
            pairs
        };
        for [c, like] in pairs(SAME) {
            if let Some(g) = all.get(&like).cloned() {
                all.insert(c, g);
            }
        }
        for (name, letters) in ACCENTS {
            for [c, base] in pairs(letters) {
                let Some(g) = all.get(&base) else { continue };
                let y = match name {
                    "tail" | "ogonek" => 0.0,
                    _ if base.is_uppercase() => 0.83,
                    _ if matches!(base, 'd' | 't') => 0.80,
                    _ => 0.65,
                };
                let x = if name == "ogonek" {
                    g.to - 0.06
                } else {
                    (g.from + g.to) / 2.0
                };
                let mut lines = g.lines.clone();
                lines.extend(read(accent(name), [x, y]));
                let new = Glyph { lines, ..*g };
                all.insert(c, new);
            }
        }
        all
    })
}

fn missing() -> &'static Glyph {
    static BOX: OnceLock<Glyph> = OnceLock::new();
    BOX.get_or_init(|| Glyph {
        lines: read("m 3 0 l 3 70 l 42 70 l 42 0 l 3 0", [0.0; 2]),
        from: 0.03,
        to: 0.42,
    })
}

/// The side of an emoji, and how far it reaches below the line the letters stand on.
const EMOJI: f64 = 1.12;
const BELOW: f64 = 0.2;

/// What the system draws as a colored picture. `g` is what one sees as one letter.
pub(crate) fn is_emoji(g: &str) -> bool {
    let mut chars = g.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    // Asks for a picture, or is a key with a digit on it.
    if chars.any(|c| c == '\u{fe0f}' || c == '\u{20e3}') {
        return true;
    }
    let pictures = matches!(first, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}'
        | '\u{2300}'..='\u{23ff}' | '\u{2b00}'..='\u{2bff}' | '\u{3297}' | '\u{3299}');
    pictures && !glyphs().contains_key(&first)
}

fn width_of(g: &str) -> f64 {
    if is_emoji(g) {
        EMOJI + BESIDE
    } else {
        g.chars().map(width).sum()
    }
}

/// Cannot be seen and takes no room.
fn is_nothing(c: char) -> bool {
    c.is_control() || matches!(c, '\u{fe0f}' | '\u{200d}')
}

pub(crate) fn width(c: char) -> f64 {
    match c {
        ' ' | '\u{a0}' => SPACE,
        '\t' => SPACE * 4.0,
        c if is_nothing(c) => 0.0,
        c => {
            let g = glyphs().get(&c).unwrap_or(missing());
            g.to - g.from + WIDTH + 2.0 * BESIDE
        }
    }
}

/// All letters that are drawn by us.
pub(crate) fn own_letters() -> impl Iterator<Item = char> {
    glyphs().keys().copied()
}

/// Whether we have all of it ourselves.
fn is_own(text: &str) -> bool {
    let own =
        |c: char| c.is_ascii() || c.is_whitespace() || is_nothing(c) || glyphs().contains_key(&c);
    text.is_ascii()
        || text.chars().all(own)
        || text
            .graphemes(true)
            .all(|g| is_emoji(g) || g.chars().all(own))
}

/// Letters that came later. In older versions each of them is an empty box, which is one stroke.
const LATER: &str = "ґҐєЄђЂћЋљЉњЊџЏ";

/// A letter that stands at a place.
pub(crate) fn letter(c: char, [x, y]: P) -> Vec<Line> {
    if c.is_whitespace() || is_nothing(c) {
        return Vec::new();
    }
    let g = glyphs().get(&c).unwrap_or(missing());
    put(g, [x + BESIDE + WIDTH / 2.0 - g.from, y])
}

pub(crate) fn missing_at([x, y]: P) -> Vec<Line> {
    let g = missing();
    put(g, [x + BESIDE + WIDTH / 2.0 - g.from, y])
}

fn put(g: &Glyph, [left, y]: P) -> Vec<Line> {
    let one = |l: &Line| Line {
        points: l.points.iter().map(|p| [p[0] + left, y - p[1]]).collect(),
        handles: l
            .handles
            .iter()
            .map(|h| [h[0], -h[1], h[2], -h[3]])
            .collect(),
        ..l.clone()
    };
    g.lines.iter().map(one).collect()
}

/// A picture with its middle at `x`, beside letters that stand on `y`.
pub(crate) fn emoji(g: &str, x: f64, y: f64) -> Line {
    let (l, r) = (x - EMOJI / 2.0, x + EMOJI / 2.0);
    let (t, b) = (y + BELOW - EMOJI, y + BELOW);
    Line {
        points: vec![[l, t], [r, t], [r, b], [l, b]],
        handles: Vec::new(),
        emoji: Some(g.into()),
        thick: 0.0,
    }
}

// --- Between two letters ---

/// So much nearer than usual two letters come at the most.
const CLOSER: f64 = 0.11;

/// How much nearer to each other two letters stand than others, as below 0: where the space between them is larger than
/// between two straight lines, as in "To" and "AV".
pub(crate) fn kern(a: char, b: char) -> f64 {
    static ALL: OnceLock<HashMap<(char, char), f64>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        // An accent changes nothing, and digits stay below each other.
        let latin = ('a'..='z').chain('A'..='Z').chain(".,:;-–'\"!?)]".chars());
        let cyrillic = ('а'..='я')
            .chain('А'..='Я')
            .chain("ґҐєЄђЂћЋљЉњЊџЏ.,:;-–!?)]".chars());
        let mut out = HashMap::new();
        for set in [latin.collect::<Vec<_>>(), cyrillic.collect()] {
            let ink: Vec<_> = set.iter().map(|c| (*c, ink(*c))).collect();
            for (a, left) in &ink {
                for (b, right) in &ink {
                    let by = nearer(left, right);
                    if by < -0.012 {
                        out.insert((*a, *b), by);
                    }
                }
            }
        }
        out
    });
    all.get(&(bare(a), bare(b))).copied().unwrap_or(0.0)
}

/// Without its accent.
fn bare(c: char) -> char {
    static ALL: OnceLock<HashMap<char, char>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let mut out = HashMap::new();
        for (_, letters) in ACCENTS {
            let c: Vec<char> = letters.chars().collect();
            out.extend(c.as_chunks::<2>().0.iter().map(|[c, base]| (*c, *base)));
        }
        out
    });
    // One that is easy to see beside others, such as į, keeps its own room.
    all.get(&c).copied().unwrap_or(c)
}

/// Points along its lines, from where its room begins, and how much room it has.
fn ink(c: char) -> (Vec<P>, f64) {
    let mut out = Vec::new();
    for l in letter(c, [0.0; 2]) {
        for i in 1..l.points.len() {
            let (a, b) = (l.points[i - 1], l.points[i]);
            let (h0, h1) = (l.handles[i - 1], l.handles[i]);
            let z = [
                a,
                [a[0] + h0[2], a[1] + h0[3]],
                [b[0] + h1[0], b[1] + h1[1]],
                b,
            ];
            out.extend((0..=12).map(|k| crate::middle::on(&z, f64::from(k) / 12.0)));
        }
    }
    (out, width(c))
}

fn nearer((a, wide): &(Vec<P>, f64), (b, _): &(Vec<P>, f64)) -> f64 {
    // What is at the same height counts, and a little above and below it.
    let usual = WIDTH + 2.0 * BESIDE;
    let gap = a.iter().flat_map(|p| {
        b.iter().map(|q| {
            let (x, y) = (q[0] + wide - p[0], (q[1] - p[1]) * 1.1);
            x.hypot(y) + if x < 0.0 { x } else { 0.0 }
        })
    });
    let gap = gap.fold(f64::MAX, f64::min);
    -((gap - usual) * 0.8).clamp(0.0, CLOSER)
}

// --- Texts ---

/// Where some letters stand that belong together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// Bytes.
    pub from: usize,
    pub to: usize,
    /// Left and right edge, and the line that they stand on.
    pub x: [f64; 2],
    pub y: f64,
    /// It is read from right to left.
    pub back: bool,
}

/// A text for letters of height 1. y goes down, and the first line stands on 0.
#[derive(Clone, Default)]
pub struct Layout {
    pub lines: Vec<Line>,
    pub cells: Vec<Cell>,
    /// Where a caret stands before each byte that has one, in the order of the bytes.
    carets: Vec<(usize, P)>,
    /// Right end, and the line that the last row stands on.
    pub size: P,
    /// It begins at the right.
    pub back: bool,
    /// Other computers, or older versions, may make another number of strokes of it.
    pub differs: bool,
    /// What it was made of.
    text: String,
    wrap: f64,
    /// With our own letters: how many lines there are before each cell. Otherwise it is empty.
    before: Vec<u32>,
}

impl Layout {
    pub fn new(text: &str, wrap: f64) -> Self {
        let mut out = match is_own(text) {
            true => Self::own(text, wrap),
            false => crate::letters::layout(text, wrap).unwrap_or_else(|| Self::own(text, wrap)),
        };
        (out.text, out.wrap) = (text.into(), wrap);
        out
    }

    /// The same for a text that somebody has changed: what is before that stays as it is. With how many of the first lines
    /// are still the same ones.
    pub fn next(mut old: Arc<Self>, text: &str, wrap: f64) -> (Arc<Self>, usize) {
        let same_edge = old.wrap.to_bits() == wrap.to_bits();
        if same_edge && old.text == text {
            let all = old.lines.len();
            return (old, all);
        }
        let from = old
            .cut(text)
            .filter(|_| same_edge && !old.before.is_empty());
        let Some(from) = from.filter(|&f| is_own(&text[f..])) else {
            return (Arc::new(Self::new(text, wrap)), 0);
        };
        let l = Arc::make_mut(&mut old);
        let n = l.cells.partition_point(|c| c.from < from);
        let kept = l.before.get(n).map_or(l.lines.len(), |b| *b as usize);
        l.lines.truncate(kept);
        l.cells.truncate(n);
        l.before.truncate(n);
        l.carets.truncate(l.carets.partition_point(|c| c.0 < from));
        l.size[0] = l.cells.iter().map(|c| c.x[1]).fold(0.0, f64::max);
        let at = l.cells.last().map_or([0.0; 2], |c| [c.x[1], c.y]);
        l.go_on(text, from, at);
        l.text.clear();
        l.text.push_str(text);
        l.differs = text.contains(|c| LATER.contains(c));
        (old, kept)
    }

    /// Whether it was made of this. In a spiral, a new line is a space.
    pub fn is_of(&self, text: &str, wrap: f64) -> bool {
        let same = |(a, b): (u8, u8)| a == b || a == b' ' && b == b'\n';
        self.wrap.to_bits() == wrap.to_bits()
            && self.text.len() == text.len()
            && self.text.bytes().zip(text.bytes()).all(same)
    }

    /// Where a word begins up to which a text is the same, and after which nothing depends on what was before.
    fn cut(&self, text: &str) -> Option<usize> {
        let same = text.bytes().zip(self.text.bytes());
        let same = same.take_while(|(a, b)| a == b).count();
        let b = text.as_bytes();
        // A space that is one byte, and after it something that no sign can belong to.
        (1..same)
            .rev()
            .find(|&i| {
                b[i - 1] == b' '
                    && (b[i].is_ascii_graphic()
                        || b[i] >= 0xc3 && b[i] < 0xcc
                        || b[i] >= 0xd0 && b[i] < 0xd4)
            })
            .filter(|&i| text.is_char_boundary(i))
    }

    /// `ends`: the byte after the last one of each row that is not broken, and where a caret stands there.
    pub(crate) fn of(
        lines: Vec<Line>,
        cells: Vec<Cell>,
        ends: Vec<(usize, P)>,
        size: P,
        back: bool,
    ) -> Self {
        let begin = |c: &Cell| (c.from, [c.x[usize::from(c.back)], c.y]);
        let mut carets: Vec<(usize, P)> = cells.iter().map(begin).chain(ends).collect();
        carets.sort_by_key(|c| c.0);
        carets.dedup_by_key(|c| c.0);
        Self {
            lines,
            cells,
            carets,
            size,
            back,
            differs: true,
            ..Self::default()
        }
    }

    /// With our own letters only.
    fn own(text: &str, wrap: f64) -> Self {
        let mut out = Self {
            differs: text.contains(|c| LATER.contains(c)),
            wrap,
            ..Self::default()
        };
        out.go_on(text, 0, [0.0; 2]);
        out
    }

    /// Lays out the text from a byte on, which comes at `x` in a row that stands on `y`.
    fn go_on(&mut self, text: &str, mut at: usize, [mut x, mut y]: P) {
        let out = self;
        let wrap = if out.wrap > 0.0 { out.wrap } else { f64::MAX };
        for row in text[at..].split('\n') {
            let mut last = None;
            // Words with the spaces after them.
            let mut rest = row;
            while !rest.is_empty() {
                let word = rest
                    .find(|c: char| !c.is_whitespace())
                    .unwrap_or(rest.len());
                let end = rest[word..].find(char::is_whitespace);
                let end = end.map_or(rest.len(), |e| {
                    let after = &rest[word + e..];
                    let space = after.find(|c: char| !c.is_whitespace());
                    word + e + space.unwrap_or(after.len())
                });
                let (part, more) = rest.split_at(end);
                let long = long(part.trim_end());
                if x > 0.0 && x + long > wrap {
                    (x, y, last) = (0.0, y + LINE, None);
                }
                for g in part.graphemes(true) {
                    let w = width_of(g);
                    let first = g.chars().next();
                    x += last.zip(first).map_or(0.0, |(a, b)| kern(a, b));
                    // A word that is longer than a line.
                    if x > 0.0 && x + w > wrap && !g.starts_with(char::is_whitespace) {
                        (x, y) = (0.0, y + LINE);
                    }
                    if is_emoji(g) {
                        out.before.push(out.lines.len() as u32);
                        out.lines.push(emoji(g, x + w / 2.0, y));
                        out.cell((at, at + g.len()), [x, x + w], y);
                        last = None;
                        at += g.len();
                    } else {
                        let mut x = x;
                        for c in g.chars() {
                            out.before.push(out.lines.len() as u32);
                            out.lines.extend(letter(c, [x, y]));
                            out.cell((at, at + c.len_utf8()), [x, x + width(c)], y);
                            x += width(c);
                            at += c.len_utf8();
                        }
                        last = first;
                    }
                    x += w;
                    out.size[0] = out.size[0].max(x);
                }
                rest = more;
            }
            out.carets.push((at, [x, y]));
            out.size[1] = y;
            at += 1;
            (x, y) = (0.0, y + LINE);
        }
    }

    fn cell(&mut self, (from, to): (usize, usize), x: [f64; 2], y: f64) {
        self.carets.push((from, [x[0], y]));
        self.cells.push(Cell {
            from,
            to,
            x,
            y,
            back: false,
        });
    }

    /// Where the caret stands before a byte.
    pub fn caret(&self, byte: usize) -> P {
        let i = self.carets.partition_point(|c| c.0 < byte);
        self.carets
            .get(i)
            .or(self.carets.last())
            .map_or([0.0; 2], |c| c.1)
    }

    /// The byte nearest to a place.
    pub fn byte_at(&self, p: P) -> usize {
        let far = |c: &P| {
            let row = ((p[1] + 0.35 - c[1] + LINE / 2.0) / LINE).floor().abs();
            row * 1e6 + (p[0] - c[0]).abs()
        };
        let best = self
            .carets
            .iter()
            .min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
        best.map_or(0, |c| c.0)
    }

    /// Where the letters between two bytes are: left and right end, and the line that they stand on. In a row that goes both
    /// ways it can be several parts.
    pub fn marked(&self, from: usize, to: usize) -> Vec<([f64; 2], f64)> {
        let own = self.cells.iter().filter(|c| c.from < to && c.to > from);
        let mut all: Vec<([f64; 2], f64)> = own.map(|c| (c.x, c.y)).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0[0].total_cmp(&b.0[0])));
        let mut out: Vec<([f64; 2], f64)> = Vec::new();
        for (x, y) in all {
            match out.last_mut() {
                Some(l) if l.1 == y && x[0] < l.0[1] + 0.12 => l.0[1] = l.0[1].max(x[1]),
                _ => out.push((x, y)),
            }
        }
        out
    }

    /// For each line, which of the cells it is a part of.
    pub fn cells_of_lines(&self) -> Vec<usize> {
        if !self.before.is_empty() {
            let mut out = Vec::with_capacity(self.lines.len());
            for i in 0..self.cells.len() {
                let end = self
                    .before
                    .get(i + 1)
                    .map_or(self.lines.len(), |b| *b as usize);
                out.resize(end.max(out.len()), i);
            }
            return out;
        }
        // The system joins letters as it likes, so it counts where the middle of a line is.
        let row = |y: f64| (y / LINE).round() as i64;
        let mut cells: Vec<(i64, f64, usize)> = self
            .cells
            .iter()
            .enumerate()
            .map(|(i, c)| (row(c.y), (c.x[0] + c.x[1]) / 2.0, i))
            .collect();
        cells.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let one = |l: &Line| {
            let edge = |i: usize| {
                let all = || l.points.iter().map(|p| p[i]);
                (all().fold(f64::MAX, f64::min) + all().fold(f64::MIN, f64::max)) / 2.0
            };
            let (x, y) = (edge(0), row(edge(1) + 0.35));
            let i = cells.partition_point(|c| (c.0, c.1) < (y, x));
            let near = [i.checked_sub(1), Some(i)]
                .into_iter()
                .flatten()
                .filter_map(|i| cells.get(i));
            let far = |c: &&(i64, f64, usize)| {
                (c.0 - y).abs() as f64 * 1e6
                    + ((c.1 - x).abs() - (self.cells[c.2].x[1] - self.cells[c.2].x[0]) / 2.0)
            };
            near.min_by(|a, b| far(a).total_cmp(&far(b)))
                .map_or(0, |c| c.2)
        };
        self.lines.iter().map(one).collect()
    }

    /// Rows that are read from right to left end at the right edge of something so wide.
    pub fn to_edge(&mut self, wide: f64) {
        if !self.back || wide <= self.size[0] {
            return;
        }
        let by = wide - self.size[0];
        self.lines
            .iter_mut()
            .flat_map(|l| &mut l.points)
            .for_each(|p| p[0] += by);
        self.cells
            .iter_mut()
            .for_each(|c| c.x = c.x.map(|v| v + by));
        self.carets.iter_mut().for_each(|c| c.1[0] += by);
        self.size[0] = wide;
    }
}

/// How long a word is.
fn long(word: &str) -> f64 {
    let mut last = None;
    let mut sum = 0.0;
    for g in word.graphemes(true) {
        let first = g.chars().next().filter(|_| !is_emoji(g));
        sum += width_of(g) + last.zip(first).map_or(0.0, |(a, b)| kern(a, b));
        last = first;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_letters_can_be_read() {
        for c in "abcdefghijklmnopqrstuvwxyzäöüßABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÜ0123456789.,:;!?()[]{}/\\|-–—_+=<>*#%&@~^°€$£§…„“”‚‘’«»→←↑↓✓☐☑'\"`´éèêçñåøæœабвгдеёжзийклмнопрстуфхцчшщъыьэюяАБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ".chars() {
            let g = glyphs().get(&c).unwrap_or_else(|| panic!("no {c}"));
            assert!(!g.lines.is_empty() && g.to >= g.from, "{c}");
            for l in &g.lines {
                assert!(l.points.len() > 1 && l.points.len() == l.handles.len(), "{c}");
                let inside = |p: &P| (-0.1..1.0).contains(&p[0]) && (-0.3..1.0).contains(&p[1]);
                assert!(l.points.iter().all(inside), "{c}");
            }
        }
    }

    /// However a text is changed, it is the same as if all of it was laid out anew.
    #[test]
    fn what_was_before_a_change_stays() {
        let parts = [
            "one ",
            "two\n",
            " ",
            "дом, ",
            "Ґанок ",
            "😀 ",
            "e\u{301} ",
            "ß",
            "wwwwwwwwwwwwwwww ",
            "\n\n",
            "AVATo ",
            "é ",
            "漢字 ",
            "  x",
        ];
        let mut n = 7u64;
        let mut next = |below: usize| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (n >> 33) as usize % below
        };
        let mut kept_any = 0;
        for wrap in [0.0, 6.0] {
            let mut text = String::new();
            let mut l = Arc::new(Layout::new("", wrap));
            for round in 0..600 {
                let ends: Vec<usize> = text
                    .char_indices()
                    .map(|c| c.0)
                    .chain([text.len()])
                    .collect();
                // Mostly near the end, as when somebody writes.
                let i = ends.len() - 1 - next(ends.len().min(if round % 5 == 0 { 400 } else { 6 }));
                match next(4) {
                    0 => text.truncate(ends[i]),
                    _ => text.insert_str(ends[i], parts[next(parts.len())]),
                }
                if let Some(at) = text.find('漢').filter(|_| round % 3 == 0) {
                    // Scripts that are not our own have no beginning that stays.
                    text.truncate(at);
                }
                let before = l.lines.clone();
                let kept;
                (l, kept) = Layout::next(l, &text, wrap);
                let new = Layout::new(&text, wrap);
                let same = |a: &Line, b: &Line| {
                    a.points == b.points && a.handles == b.handles && a.emoji == b.emoji
                };
                assert!(
                    l.lines.len() == new.lines.len()
                        && l.lines.iter().zip(&new.lines).all(|(a, b)| same(a, b)),
                    "{text:?}"
                );
                assert!(before[..kept].iter().zip(&l.lines).all(|(a, b)| same(a, b)));
                assert_eq!(
                    (&l.cells, &l.carets, l.back, l.differs),
                    (&new.cells, &new.carets, new.back, new.differs),
                    "{text:?}"
                );
                assert!(
                    (0..2).all(|i| (l.size[i] - new.size[i]).abs() < 1e-9),
                    "{text:?}"
                );
                kept_any += usize::from(kept > 0);
            }
        }
        assert!(kept_any > 300, "{kept_any}");
    }

    #[test]
    fn lines_break_between_words_and_carets_follow() {
        let text = "one two\nthree";
        let l = Layout::new(text, 0.0);
        assert_eq!(l.size[1], LINE);
        assert_eq!(l.caret(0), [0.0, 0.0]);
        assert_eq!(l.caret(8), [0.0, LINE]);
        assert_eq!(l.caret(text.len())[1], LINE);
        for (i, _) in text.char_indices() {
            assert_eq!(l.byte_at(l.caret(i)), i);
        }
        let narrow = Layout::new(text, 3.0);
        assert_eq!(narrow.caret(4), [0.0, LINE]);
        assert_eq!(narrow.size[1], 2.0 * LINE);
        assert!(narrow.size[0] <= 3.0 + SPACE);
        // Even a word that does not fit.
        assert!(Layout::new("wwwwwwwwww", 2.0).size[1] > 2.0);
        assert!(Layout::new("", 5.0).lines.is_empty());
    }

    #[test]
    fn emojis_are_one_picture_each() {
        // A plain one, a family of several, a flag, a skin color, a key, and hearts of both kinds.
        for e in ["😀", "👨‍👩‍👧", "🇩🇪", "👍🏽", "1️⃣", "❤️", "🧑‍🚀", "⭐", "☀️"]
        {
            let l = Layout::new(e, 0.0);
            assert_eq!(l.lines.len(), 1, "{e}");
            assert_eq!(l.lines[0].emoji.as_deref(), Some(e));
        }
        for plain in ["♥", "✓", "☐", "1", "→", "ä"] {
            assert!(
                Layout::new(plain, 0.0)
                    .lines
                    .iter()
                    .all(|l| l.emoji.is_none()),
                "{plain}"
            );
        }
        // The caret only stands beside it.
        let text = "a👨‍👩‍👧b";
        let l = Layout::new(text, 0.0);
        let end = text.len() - 1;
        assert!(l.caret(end)[0] > l.caret(1)[0] + 1.0);
        assert_eq!(l.byte_at(l.caret(end)), end);
        assert_eq!(l.byte_at(l.caret(1)), 1);
        // They break like words that are too long.
        assert_eq!(Layout::new(&"😀".repeat(10), 6.0).size[1], LINE);
    }
}
