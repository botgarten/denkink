# The website

What [denkink.app](https://denkink.app) shows. Everything in `public/` goes online as it is: there is nothing to build, and nothing
is loaded from anywhere else.

    python3 -m http.server 8940 --directory site/public

| File | What it does |
|---|---|
| `public/index.html`, `style.css` | The page |
| `public/paper.js` | The paper one can draw on. A stroke becomes neat by the same rules as in `app/core/src/shapes.rs` |
| `public/loops.js` | The silent scenes play while they are seen |
| `public/along.js` | Below "Denk it!", whoever agrees with the question gets answers |
| `public/_headers` | What Cloudflare Pages sends along: only files of this site may be loaded |
| `font.py` | Makes the web font out of the app's letters in `app/core/src/font.rs` |
| `media.sh` | Makes the film and the scenes, small enough for the web, out of the film in full quality |

**Links that go out are placeholders.** Each is `href="#todo-NAME"`, and `grep -no '#todo-[a-z]*' site/public/index.html` finds them.
Imprint and privacy need pages of their own.

Who has asked the system for less motion sees no flights, and the scenes stand still until they are started.
