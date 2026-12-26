# Phase 7: people at one canvas

Somebody shares the drawing that is open, sends an invitation, and lets the others in. From then on everybody draws
on the same canvas, from their own Mac, together with the agents of phase 6. The computers talk to each other
over [iroh](https://www.iroh.computer), and there is no server of ours.

## How it is used

- The button in the upper right corner, or ⇧J: share this drawing, copy the invitation, see who is there, send somebody
  away, stop sharing.
- An invitation is a link, `denkink://join/…`. It can be pasted anywhere on a canvas (⌘V), and the installed app also
  opens it with a click.
- Whoever has an invitation can only ask. The one who shares sees "Ben wants to draw with you" and decides. If the app is
  behind others, its icon in the Dock jumps once.
- The shared drawing opens as a new one. What one had open is kept.
- Everybody sees the pointers, names and seats of the others, and of their agents. What is new from others shines for a
  moment in their color, unless one has seen how it was drawn.
- A line, a neat shape and an arrow can be seen by all while they are drawn.
- `--share`, `--join LINK` and `--name NAME` do the same from a terminal. With `--try` two windows on one Mac can be tried
  without touching a drawing.

## Rules

- **The one who shares is in the middle.** All messages go through that computer, and it ends when they stop, open
  another drawing, or quit. The guests keep what they have as their own copy.
- **Everybody who is in can change everything.** There is no "only look" yet.
- **Layers, places and paper are shared.** Which layers one sees, which one is drawn on, and where one looks are not.
- **If the line breaks, one draws on.** It is tried again for ten to twenty minutes, and once it is back both sides get what they have
  missed. Nobody has to be let in twice.
- **Undo takes back one's own changes only**, as with agents.

## One table for all

- **Whoever opens the table brings the agents.** They run on that computer, with that person's Claude Code or opencode and its
  limits. Everybody sees the table, and its name says whose it is: "Table with scout, designer · from Mia".
- **Everybody can give them tasks**, with `@name` or as a question. The agents are told who has said it. A question
  looks the same everywhere, with who has heard it.
- **Only the one who has opened it** calls agents, stops them, moves the table and closes it. For the others, J shows
  where it is.
- **There is one table.** If two open one at the same moment, the one who shares decides: their own counts, or else the
  one they heard of first. The other one is closed, and its window says so.
- **If that person leaves or their line breaks**, the agents are gone for the others and the cards stay. Somebody else
  can open a table then. If nobody has, it is there again as soon as the line is back.
- **The table can be handed over.** Whoever has Claude Code or opencode sees "Take over" beside its name. The one who has the table is
  asked "Ben wants to run the agents" and decides. The agents start anew at the other computer, with their names, what they
  are for, what they go on doing and what they have heard. What one was working on, it is asked again there. Agents of
  one's own go along in words, but they are not added to the list of the other one.
- What agents can do is not more than before: the canvas, and searching the web. Whether an image may be loaded is
  asked where the table was opened.

## Talking

- **As soon as somebody else is in, a microphone stands beside the seats.** A click or ⇧M turns it on and off. It is always
  off at the beginning, and it goes off when the last one has left. macOS asks once whether Denkink may use it.
- **One hears the others without doing anything.** For that the own microphone is not opened.
- **Who speaks has a ring around their seat,** as wide as they are loud. The own ring is around the microphone. As soon as
  anybody has it on, those who have not carry a small sign.
- **Off means that nothing is sent.** The microphone itself is given back half a minute later, so that it is there at
  once if one goes on. Until then macOS shows that it is in use.
- Echo and steady noise are taken away by macOS, all are made about as loud, and several at once do not break the sound.
  What is left of the noise is taken away before it is sent, see PHASE8.
- Speech goes as Opus with about 48 kbit/s, in pieces of 20 ms that may be lost, and only while somebody speaks. The one
  who shares passes it on, and nobody can speak for somebody else. It does not go through the window, so it goes on while
  that is covered.
- A piece that is missing is guessed from the last wave of the voice. How much is gathered before it is played, from 60 to
  280 ms, depends on how unevenly pieces have come in the last ten seconds.

## Faces

- **Beside the microphone stands a camera.** A click or ⇧V turns it on and off. It is always off at the beginning, and it
  goes off when the last one has left. macOS asks once whether Denkink may use it. Once it is on, one sees oneself in the
  button, as in a mirror.
- **Whoever is seen has their face in their seat** instead of the letter, and the seat is a little larger. A click makes
  the face large, one at a time and only here, and one can draw on beside it. Another click makes it small again. Below
  it, *Show* leads to where they are. Without a face a click on the seat leads there at once, as before.
- **Off means that the camera is given back,** at once, and that the letter is there again for everybody.
- A square of 320 pixels is cut out of the middle and sent as H.264, which macOS does in both directions. On a good line
  that is up to 400 kbit/s for each face, 15 pictures a second. The one who shares sends each face on to all others, so
  their line has to carry most.
- Pictures go in packets that may be lost, on the same way as speech, but speech goes first: where too much waits already,
  pictures are left out. Whoever misses one keeps the last and asks for a whole new one. If that happens often, all get
  coarser pictures for a while, and then fewer.
- Nobody can show a face for somebody else, and whoever is not let in sees nothing.
- All faces share one beat, about 16 times a second, in which the window is drawn anew.

Measured in a window with made-up guests on the same Mac: between 10 and 20 % of one core, for one face as for three, and
between 20 and 35 % with the own camera on as well. With three faces, the own camera and the microphone it is about 40 %,
at times over 50 %, and the largest part of that is what macOS does with the sound. Each face came with about 14 pictures
a second, and the memory did not grow. Agents have no faces.

## Strokes that are being drawn

They come with the word of where somebody points, up to 25 times a second, in packets that may get lost. So each one
tells the last points again, and every few times some of the older ones. What is missing in between is a straight line
until it comes. A version that knows only pointers does not mind what follows them.

Such a stroke has the id that it will have when it is finished. That is how the finished one, which comes on the safe
way, takes its place. The one that was growing stays until the finished one can really be seen, so nothing flickers.
One that was given up goes, and if nothing is heard of one for five seconds, it goes as well. None of this is in the
drawing: it is not saved, cannot be chosen and is no step that can be taken back.

The renderer has 16 places for them besides the own live stroke. They keep nobody from zooming.

## What somebody writes, erases and moves

Everybody sees this while it is done, too. There are two ways, because the two things are different.

**Writing and erasing** change the strokes themselves, so they go on the safe way as real changes, about eight times a
second, and less often if there is much of it. Each message says whether there is more to come. As long as there is,
agents at the table wait, and the one who shares puts nothing right: half of a text is not something left over. However
it ends, all that was told is told once more as it stays, at once, even if it is already in the hand again. For whoever
writes it is still one step.

**Moving, turning, scaling and bending** change nothing before one lets go. Only which strokes they are and how they
move is told, in packets that may get lost, as with strokes that are being drawn. The others hide these strokes and show
them where they are held, on top of everything, and arrows follow. Up to twelve arrows are told. The table moves in the
same way, with what lies on it, and also while it is made larger. When it is let go, the change comes on the safe way,
and the tiles take over once they can show it. If nothing has come of it, everything glides back. If nothing is heard of
a hand for five seconds, it counts as empty.

What is in the hand here is never moved by somebody else: whoever takes it here has it here, and at the end the later
change counts, as always. The renderer shows up to six such hands at once. Of more, one sees only the result.

Older versions of the app read these messages and see what they saw before. Of writing and erasing they see more, but
without knowing that it is not finished. That follows from how they read messages and has not been tried with one.

## Who sees what

Everything is encrypted from one computer to the other. To find each other, and where no direct way is found, iroh uses
public servers of its makers (n0). They see which addresses talk to each other, when and how much, but not what. The name
that others see is the first name of the account until one changes it in the panel. The key of a sharing is
new each time, so old invitations open nothing.

## How copies become the same

No library, as tried before in [trials/crdt](trials/crdt/README.md). Each stroke has four parts: whether it is there, its
place in the order, its look, and its shape. Each part has a stamp: a counter that goes on with everything one hears,
and who made it. The later stamp counts, and with equal counters the higher number. So two people can color and move
the same stroke at once, and both stay. A text or a card is one unit in this: whoever writes in it says how all of it is.

What the rules cannot see is put right by the one who shares alone: letters of a card that is gone, arrows that point at
nothing, strokes of a deleted layer.

Images go once, by the hash of their file, on a way of their own, so that no stroke waits for a photo.

| Part | File |
|---|---|
| Stamps, messages, merging | [merge.rs](app/core/src/merge.rs) |
| What was changed on the board, what comes, putting right | [share.rs](app/core/src/board/share.rs) |
| Who is there, welcome, coming back, images, pointers | [session.rs](app/core/src/session.rs) |
| Strokes that are being drawn | [growing.rs](app/core/src/board/growing.rs) |
| What somebody holds in their hand | [hands.rs](app/core/src/board/hands.rs) |
| The table and what is said to agents, for everybody | [common.rs](app/core/src/board/table/common.rs) |
| Handing it over | [handover.rs](app/core/src/session/handover.rs), [handover.rs](app/core/src/board/table/handover.rs) |
| iroh, invitations, limits | [link.rs](app/core/src/link.rs) |
| Microphone, loudspeaker, mixing | [talk.rs](app/core/src/talk.rs) |
| Faces: lost pictures, thin lines, on and off | [face.rs](app/core/src/face.rs) |
| Camera and H.264 of macOS | [mac.rs](app/core/src/face/mac.rs) |
| Panel and questions | [people.rs](app/src/people.rs) |

## Tests

- Three copies with random changes, late messages, cut lines and undo: in the end all have the same drawing. More than a
  thousand random runs in the last versions without a difference.
- Two of them at the same card, as wildly as possible: no letter and no arrow is left over.
- Real connections on one Mac: coming in, drawing, an image, a third one whose settings were copied from the first, a
  line that is cut three times, somebody who is not wanted, the end.
- Whoever was not let in is not heard, whatever they send. About 15,000 damaged messages do no harm: they are refused as a whole, or
  they can be read and shown.
- Three people at one table over real connections: tasks from guests, a table at a guest, two tables at once, a line that
  breaks, and an answer that everybody gets. 9,000 damaged messages about the table do no harm.
- The table handed over from the host to a guest, to another guest, and back, with a no in between, two who want it, and
  an answer of somebody who has no table. Also to somebody who starts agents with opencode.
- Two windows of the app over the real network, with the relay of iroh.
- Three people who talk, each with a tone of their own: everybody hears both others and never themself. Off is silent,
  whoever is not in is not heard and hears nothing, nobody speaks for somebody else, and after a cut line it goes on.
- Speech over a line that loses every 20th piece and mixes up the others: no gap. After a line has stood still, what is
  late is made up for.
- Three people who see each other, each with a color of their own, over real connections and real H.264: everybody sees
  both others, off is off and gives the camera back, whoever is not in sees nothing and is not seen, nobody shows a face
  for somebody else, and after a cut line it goes on. Pictures with lost, doubled, mixed up and damaged pieces.
- Three people who draw over real connections, the host and guests, with pen, marker and arrow: both others see it before
  it is finished, no drawing has it before, and in no frame it is gone. A neat shape, one that is given up, and somebody
  who leaves while they draw. Lost, overtaken and damaged packets, also in the random runs with three copies.
- Three people, the host and guests, who write, erase, move a card with its arrow and bend a line: both others see it
  before it is done, no drawing has the move before, and in no frame something is missing or there twice. Each of them
  taken back in the middle, and somebody who leaves with something in their hand. The table moved by a guest.
- The same without any rest in between, so that a text is moved in the moment in which it is finished. A try in a real
  window had shown that half of the text got lost then.
- Eight mistakes built in on purpose, such as a late packet that fills an empty hand again. The tests noticed each.
- A real window with the real camera, and a guest that only measured how bright the pictures were. The button gave the
  camera back.
- A real window with a real microphone and loudspeaker, and a guest that only measures. A tone that came out of the
  loudspeaker came back about 200 times weaker. It has not been checked how loud the Mac was set at that time.

## Measured

On the Mac of phase 6, both ends in one program, the profile `quick`:

| Strokes | Sharing | The host stands still to let in | The guest has all | A new stroke is there |
|---:|---:|---:|---:|---:|
| 1,000 | 1 ms | 0 ms | 0.05 s | 4 ms |
| 20,000 | 9 ms | 3 ms | 0.7 s | 7 ms |
| 100,000 | 49 ms | 22 ms | 3.3 s | 12 ms |

A guest who draws all the time costs the window of the host about 15 % of one core, not more than their pointer alone.
One who writes, moves a card and erases all the time costs between 6 and 15 %, and at rest it is between 1 and 5 %.

Over the internet the way between the computers comes on top. That has not been measured between two places.

## Not yet

- Real agents in a shared drawing. The tests play them, and so did a try with two windows.
- Only looking, without changing.
- Going on with the same shared drawing after the app was quit. A guest who comes again gets a new copy.
- Going on while the one who shares is away.
- Two Macs in two networks have not been tried yet. How a conversation sounds to people has not been judged either.
- Faces over a line that is really thin. The tests lose packets, but all of them run on one Mac.
