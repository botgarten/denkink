"""Copies a font under the name that the one with the emojis has on Windows. Only for tests with Wine."""

import sys
from fontTools.ttLib import TTFont

font = TTFont(sys.argv[1])
for record in font["name"].names:
    if record.nameID in (1, 4, 16):
        record.string = "Segoe UI Emoji"
    if record.nameID == 6:
        record.string = "SegoeUIEmoji"
font.save(sys.argv[2])
