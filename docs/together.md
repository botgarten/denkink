# Drawing together

Somebody shares the drawing that is open, and others come in with an invitation or because they are contacts. From then on
everybody draws on the same canvas, on a Mac or a phone, together with the agents at the table. The devices talk to each other
over [iroh](https://www.iroh.computer). There is no server and no web page of ours.

The measure: **as few steps as possible.** Whoever has drawn together once needs no link, no clipboard and no knocking any more.

## How it is used

- The button in the upper right corner, or ⇧J: share this drawing, copy the invitation, see who is there, send somebody
  away, stop sharing.
- An invitation is a link, `denkink://join/…`. It can be pasted anywhere on a canvas (⌘V), and the installed app also
  opens it with a click.
- The first one who comes with an invitation is in, and so are contacts who were called. Everybody else knocks: the one who
  shares sees "Ben wants to draw with you" and decides. If the app is behind others, its icon in the Dock jumps once.
- An invitation can also be sent as a file (`Mia invites you.denkink`), or be read as a QR code.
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
- **If the line breaks, one draws on.** It is tried again for ten to twenty minutes, and once it is back both sides get
  what they have missed. Nobody has to be let in twice.
- **Undo takes back one's own changes only**, as with agents.

## Contacts

- Whoever draws with one becomes a contact by itself, with their name and what device it is.
- The panel shows who has Denkink open. A tap on a name shares the drawing, if it is not shared yet, and invites them.
- At the other end a question comes up at the top of the window. "Join" is all it takes: contacts do not knock.
- An invitation to somebody who is not there waits, as long as the drawing is shared, and comes up when they are.
- A contact can be removed: they do not see any more when one is there, leave a session that is on, and have to knock
  again. Blocked, they cannot even knock. They are not told. What was drawn together stays with both.
- "Appear offline" hides one from all contacts.

### In the same room, and among guests

- The panel of a shared drawing shows a QR code (`app/core/src/qr.rs`, made here, without anything from elsewhere). As
  long as it is on the screen, whoever comes is in without a question. Once somebody was sent away, everybody knocks
  until the panel is opened anew: they still have the link.
- Guests of the same host become contacts of each other, if both have shown the host who they are. They can see and call
  each other. Only the host has said that it is them, so they knock when they come without having been called, until one
  of them was the guest of the other.
- Guests hear as well when somebody comes, or comes back and has changed something.

### The identity of a device

- A key of its own, made once. It is in a file beside the drawings on the Mac, outside of the app. On Android it is where
  the system never makes a backup of, because two phones with the same key would be in each other's way.
- An update never touches it. If the file cannot be read, nothing is written over it, and the panel says so.
- Only one Denkink at a time uses it. A second one on the same computer has no contacts.
- The key of a session stays another one, new each time. Within the session, both ends prove who they are by signing the
  keys of the line with it. So nobody can pass for a contact, and the identity goes to nobody without an invitation.

## Coming back

- A drawing that was shared once stays shared: it is marked in the overview, and as soon as both have it open, they are
  together again. Nobody presses anything. Until then each draws on alone, and what they have drawn comes together.
- "Stop sharing" ends that for everybody, "Leave" for the one who leaves. Both keep their copy. Whoever was not there
  hears of it the next time. Removing a contact ends it with them as well.
- Everybody has a file of their own, and beside the drawings, in the folder `Shared`, what is known of the changes on all
  sides (`app/core/src/kept.rs`). The drawing is written first. If an app ends without a word in between, or somebody
  puts an old copy of the file there, nothing counts as deleted only because it is missing.
- When they are together again, both read for a moment whether something has changed ("Ben is back and has changed
  something"). Where that was, the signs at the edges of the window say.
- If both have changed the same, one version counts: mostly of the one who has changed more in the meantime. Whoever had
  the other one finds it as a drawing of its own ("Kitchen, my version") and is asked whether it should stay. It is there
  before the question, so nothing is lost if nobody answers. Nobody is asked before they meet: what the others have done
  is only known then, and mostly it does not touch the own changes. Counted are looks, shapes and deleting, not layers,
  their names, or what is above what.
- A new name of a contact comes by itself. They are known by their identity and not by their name.
- Whoever has shared it has to be there. Two guests alone do not find each other.

Saving takes longer for a shared drawing: 1 ms with 10,000 strokes and 7 ms with 50,000, only in pauses.

## Writing in the same text

Several can write in one text or on one card at the same time. Everybody sees each letter as it is written, also of a
word that the keyboard of a phone is still at, and the carets of the others in their colors. Their names are at them
for three seconds after they have written something; later they would only hide the line above.

- Every letter has a place between two others that stays the same for all ([script.rs](../app/core/src/script.rs)). So
  it does not matter in which order letters arrive, and nothing that somebody writes takes away what somebody else
  writes.
- What two write at the same place without seeing each other, such as while the line is broken, stays apart: first all of one,
  then all of the other. That also holds if they write upwards, as in a list where whatever is new comes at its top. Letters beside one's own
  get places that begin like those, before as well as after them. That it matters in both directions is from
  [The Art of the Fugue](https://arxiv.org/abs/2305.00583). An older version may still mix up such lists, but all have the same text.
- The host knows who writes in which text. One of the writers holds the pen: only their strokes go into the drawing,
  and they say what the whole text looks like. When they end, the pen goes to the next one.
- If the line breaks, each goes on alone, and what both have written comes together when it is back. If whoever holds the
  pen is gone for good, the host finishes the text.
- The field on a phone takes what others write once the keyboard has finished its word. Until then it is only on the
  canvas, or the keyboard would lose the word.

It needs the new version on both sides. With an older one it is as before: the last one who writes wins. Taking back what
several have written is up to whoever held the pen at the end. Questions to agents are written by one person alone.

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
- **The table can be handed over.** Whoever has Claude Code or opencode sees "Take over" beside its name. The one who
  has the table is asked "Ben wants to run the agents" and decides. The agents start anew at the other computer, with
  their names, what they are for, what they go on doing and what they have heard. What one was working on, it is asked
  again there. Agents of one's own go along in words, but they are not added to the list of the other one.
- What agents can do is not more than before: the canvas, and searching the web. Whether an image may be loaded is
  asked where the table was opened.

## One thinks along for all

What "Denk it!" does ([agents.md](agents.md)) works the same way:

- **Whoever has it on brings it for everybody.** Everybody sees the shelf, what is said and where something is being done. They take
  blocks, agree, wish for something and write on the card, also without a program of their own. "Sort everything" is done as the one
  who wrote it sees the drawing. What cannot be done is on their card again.
- **Only the one who has brought it can end it.** Sharing a drawing does not stop it, and neither does the end of the session there.
- **Everybody with Claude Code or opencode can start it** if nobody has, or sees "Take over" on the shelf. The one who has it is asked
  and decides. What is on the shelf stays.
- **There is one.** If two start at the same moment, the one who shares decides, as with the table. Whoever joins does not bring along what is on
  in a drawing of their own.
- **Everybody hears of it** when it starts or when they come in: "Claude Code of Mia thinks along for all. It gets pictures of this drawing, and
  searches the web if somebody asks." Search words can hold what others have written there.
- What it draws comes from the computer that it runs on, so only that person takes it back with undo. Everybody can move and erase it.
- **Phones take part, without the shelf.** They see what is said, at the lower edge where the thumb is, with a pink point at what it is
  about. `✓` lets it be solved for everybody, `×` closes it on that phone. They hear who gets pictures of the drawing, too. Nothing of
  the programs runs there, so a phone cannot start it or take it over.
- Older versions do not show it, and see only what is on the canvas. If the one who shares has an older version, it is off.

## Talking

- **As soon as somebody else is in, a microphone stands beside the seats.** A click or ⇧M turns it on and off. It is always
  off at the beginning, and it goes off when the last one has left. macOS asks once whether Denkink may use it.
- **One hears the others without doing anything.** For that the own microphone is not opened.
- **Who speaks has a ring around their seat,** as wide as they are loud. The own ring is around the microphone. As soon as
  anybody has it on, those who have not carry a small sign.
- **Off means that nothing is sent.** The microphone itself is given back half a minute later, so that it is there at
  once if one goes on. Until then macOS shows that it is in use.
- Echo and steady noise are taken away by macOS, all are made about as loud, and several at once do not break the sound.
  What is left of the noise is taken away before it is sent.
- Speech goes as Opus with about 48 kbit/s, in pieces of 20 ms that may be lost, and only while somebody speaks. The one
  who shares passes it on, and nobody can speak for somebody else. It does not go through the window, so it goes on while
  that is covered.
- A piece that is missing is guessed from the last wave of the voice. How much is gathered before it is played, from 60 to
  280 ms, depends on how unevenly pieces have come in the last ten seconds.
- **A loudspeaker says how much it needs.** Systems fetch between 240 and 4,096 samples at once, so what is ready grows with the
  time since the last time something was fetched (`Store` in [talk.rs](../app/core/src/talk.rs)).

### Noise

The systems take away echo and some of the noise. What is left goes through one more filter before it is sent, on the
Mac and on the phone: [clean.rs](../app/core/src/talk/clean.rs) with RNNoise, a small network that knows voices, in Rust
(`nnnoiseless`, BSD-3-Clause). It computes on the device.

A filter also changes the voice, so it does as little as it can:

- It listens how loud it is while nobody speaks. In a quiet room nothing is changed.
- In a pause a tenth of the noise stays, and a third while somebody speaks, because a voice covers noise.
- Whoever speaks quietly is made louder, up to four times, but not the noise in their pauses any more.
- Speech has 48 kbit/s instead of 32.

Measured with a voice of the computer and made-up noise. "Voice" is how far it is above all that differs from it:

| | Pauses before | Pauses after | Voice before | Voice after |
|---|---|---|---|---|
| Fan | -38 dB | -51 dB | 20.9 dB | 18.6 dB |
| Street | -40 dB | -53 dB | 23.3 dB | 19.5 dB |
| Keys | -39 dB | -44 dB | 22.9 dB | 20.0 dB |
| Loud fan | -26 dB | -40 dB | 8.8 dB | 11.5 dB |

So a little noise costs a little of the voice, and with much noise the voice gets better. Real rooms have not been
tried yet. Two devices in the same room hear each other directly, and no filter for echo helps against that.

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

The identity of a device stays the same, so these servers could recognise it. Nothing of it is sent as long as there are no
contacts, or while one appears offline. Somebody who was removed and has changed their app could still find out that a device is
reachable, but nothing else.

## Where it is in the code

How copies become the same is in [changes.md](changes.md#how-copies-become-the-same).

| Part | File |
|---|---|
| Stamps, messages, merging | [merge.rs](../app/core/src/merge.rs) |
| What was changed on the board, what comes, putting right | [share.rs](../app/core/src/board/share.rs) |
| Who is there, welcome, coming back, images, pointers | [session.rs](../app/core/src/session.rs) |
| Strokes that are being drawn | [growing.rs](../app/core/src/board/growing.rs) |
| What somebody holds in their hand | [hands.rs](../app/core/src/board/hands.rs) |
| The table and what is said to agents, for everybody | [common.rs](../app/core/src/board/table/common.rs) |
| Handing it over | [handover.rs](../app/core/src/session/handover.rs), [handover.rs](../app/core/src/board/table/handover.rs) |
| Who thinks along for all, wishes and answers | [thinking.rs](../app/core/src/session/thinking.rs), [thinking.rs](../app/core/src/thinking.rs), [along.rs](../app/src/along.rs) |
| What a phone shows of it | [thought.rs](../app/android/src/thought.rs) |
| iroh, invitations, limits | [link.rs](../app/core/src/link.rs) |
| Microphone, loudspeaker, mixing | [talk.rs](../app/core/src/talk.rs) |
| Faces: lost pictures, thin lines, on and off | [face.rs](../app/core/src/face.rs) |
| Camera and H.264 of macOS | [mac.rs](../app/core/src/face/mac.rs) |
| Panel and questions | [people.rs](../app/src/people.rs) |
| Contacts and identity | [contacts.rs](../app/core/src/contacts.rs), [people.rs](../app/core/src/people.rs) |
| What is known of a shared drawing | [kept.rs](../app/core/src/kept.rs) |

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

On an M1 Max, both ends in one program, the profile `quick`:

| Strokes | Sharing | The host stands still to let in | The guest has all | A new stroke is there |
|---:|---:|---:|---:|---:|
| 1,000 | 1 ms | 0 ms | 0.05 s | 4 ms |
| 20,000 | 9 ms | 3 ms | 0.7 s | 7 ms |
| 100,000 | 49 ms | 22 ms | 3.3 s | 12 ms |

A guest who draws all the time costs the window of the host about 15 % of one core, not more than their pointer alone.
One who writes, moves a card and erases all the time costs between 6 and 15 %, and at rest it is between 1 and 5 %.

Over the internet the way between the computers comes on top. That has not been measured between two places.
