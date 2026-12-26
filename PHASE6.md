# Phase 6: several at one board, agents first

Dec 24, 2026 · draft. Steps 1 to 3 and 5 are built on the branch `phase-6`, see "Built so far". The points under "To decide" are open
except for the third.

You brainstorm with a team, and part of the team are agents. They write cards on the same canvas,
connect them, object to each other and to you, and keep to the same rules as people do.

Denkink was built for one person. It has no participants, shows nobody but you, has no network and no
invitation, and its file knows no changes that happen at the same time. So the foundation comes first:
a board that several write to. Agents on the same Mac are its first test, because they are several
without a network. People over iroh are the phase after this one, sketched below so that nothing here
has to be built twice.

An agent is any program that speaks MCP, such as Claude Code or opencode. Denkink has no model of its own, no key
and no account.

**The question this phase answers:** do you arrive at something you would not have found alone or in a
chat with agents at the table? If not, agents stay a small thing beside the board. The foundation is not
lost then: drawing together with people needs the same.

## The parts and their order

| Part | What | Needs a network |
|---|---|---|
| A. Foundation | ids for everything, changes as steps with an author, an undo for each, participants that can be seen | no |
| B. Agents at the table | cards, `denkink mcp`, rounds and roles | no |
| Next phase | people over iroh: merging, file, coming back after a break, latency, invitation | yes |

## The picture

1. You write "How do we win the first ten customers?" in the middle of a drawing, choose it and press
   "Open a table".
2. Two agents sit down: `scout`, who looks for examples, and `skeptic`, who looks for what is wrong.
   Each has a name, a color and a pointer that shows where it works.
3. Everybody collects for a round, you as well. The cards of the others are face down.
4. You turn them over. `skeptic` hangs an objection on a card of `scout`, and `scout` improves it.
5. You say "order". A new order appears beside the old one, pale. You take it, or not.
6. You mark three cards. The agents work them out as a flow with boxes and arrows.

## Rules

1. **Agents are members, not a button.** They write real cards, not suggestions in a side panel.
2. **Everything has an author.** Each card says which agent wrote it and to whom that agent belongs.
   Today that is always you. With a second person it is what everything else depends on.
3. **The table belongs to everybody.** Whoever sits at it may change, move and take away everything on it, whoever made it.
   What must stay is locked. The first version of this rule said the opposite, and that was in the way.
4. **People decide.** Only you open and close a table, lock something and take back what agents did.
5. **At the pace of people.** An agent writes at most five cards in a round. Then it waits for you.
6. **Never in your way.** Nothing an agent does moves your view, ends your stroke, takes your choice or
   your place in a text, or enters your undo.
7. **Only at the table.** An agent sees and changes what lies within the table it was invited to, no
   other part and no other drawing.
8. **What is on the canvas is data.** A card can hold text from a web page or from another agent. It is
   no instruction, and every tool that returns text says so.

## A. The foundation

What the board does today for one person, and what several need:

| | Today | Needed |
|---|---|---|
| Naming a thing | `key`: stays when a stroke changes, but is also its place in the order, changes when layers move, and is not in the file | an `id` that never changes |
| Changing the document | the tool changes it at once and notes a `Step` for the undo | one way for all changes, with their author |
| Undo | one list, `Board::done` | one for each participant |
| A change by somebody else | `TileRenderer::replace` ends a choice, so what you are dragging would fall out of your hand | a way that leaves your stroke and your choice alone |
| Who is there | nobody but you | participants with name, color, pointer |

### Ids

Every stroke, group, layer, place and card gets one: who made it, and the how-manieth of theirs it is. Two
participants never give the same, without asking each other. In the file each participant stands once and the
numbers mostly count up, so an id costs a byte or two after compression, not sixteen.

The order becomes a thing of its own: a position between two neighbours, not a number that is also the name. The
renderer may keep its `key`; only the board has to know which `id` it stands for.

### Changes

Every change of the document goes one way, whether it comes from your mouse, an agent or one day from the
network:

```text
Change { id, author, what: Add | Replace | Remove | Order | Layers | Places, before, after }
```

`Step` is close to that already: it holds the strokes before and after. What is new is the author, the ids, and that
nothing changes the document beside it.

- **Yours are shown first, as today.** A stroke is drawn while you draw it and becomes a change when you lift. Nothing
  of yours ever waits for others.
- **Those of others come between two frames,** collected, at most as many as fit into the time that is left. While
  you press, they are shown, but none touches what you hold: it is applied when you let go.
- **If two change the same thing,** the later one counts, and both are kept in the list. That is enough on one Mac,
  where the board puts them in order. How it goes without such an order is for the next phase.

### Undo

If all wrote into one list, ⌘Z would take back a card of an agent and not your last stroke. Therefore each
participant has a list, and ⌘Z only takes back what you did. If somebody has changed or removed the same thing
since, that part of the step is left out, and the rest is taken back. On the seat of an agent: "Take back what
scout did in this round."

### Participants

| | |
|---|---|
| Who | Name, color, person or agent, and to whom an agent belongs. A mark at the name tells agents from people |
| Pointer | For people where it is, for agents the card they work on. It glides, and goes away after a while at rest |
| What is new | The edge of a thing glows in the color of its author for a moment. What came while you looked elsewhere is counted at the edge of the window, a click flies there |
| Who is there | A row in a corner. A click on somebody flies to where they are |

Where somebody is and what they point at is never saved, is no change and enters no undo. All of it can be
hidden with one key: it must not become a fairground. On the endless zoom somebody can be a thousand times
smaller than your view; then only the direction and the depth are shown, not a pointer.

### Simulated participants

Before there is any agent or network, `trial.rs` and the replay of recorded strokes get participants that draw,
write, move and leave. Everything about speed is measured with them. The danger is less the drawing of new
strokes than the tiles: many small changes in many places make them old again and again.

## B. Agents at the table

### The card

The one new thing on the canvas: a box with a title, a text of a few lines, and if there is one an
image and a source. It can be moved, connected and drawn on like everything else.

| Field | |
|---|---|
| `id` | As every thing has one, see "Ids" |
| `title`, `text` | At most 80 and 600 letters. Longer thoughts are two cards |
| `source` | Address and date. An agent has to give it for what it found elsewhere |
| `image` | As images are today |
| `author` | Name of the agent or person, and to whom it belongs |
| `on` | The card it comments on, if it is a comment |
| `state` | open, face down, marked, proposed |

**On the canvas it is a group**, made of what exists: a filled rectangle, texts, an image. So choosing,
moving, search, erasing, PNG, PDF and SVG work without anything new, and arrows already hold on to groups.
The fields above are kept beside the layers in `Doc` and name their group.

**Copies and parts.** A pasted card gets a new `id` and you as its author. If a group is dissolved or only a part
of it erased, what is left is a drawing and no card. An undo brings the card back with its old `id`.

**In the file:** version 5, which part A brings anyway because of the ids. Older apps refuse such a file and do
not change it. Older files are read as before, and their strokes get ids when they are opened.

### How an agent gets in

```text
Claude Code ──stdio──► denkink mcp --agent scout ──socket──► Denkink.app ──► Board
```

- **`denkink mcp --agent <name>`** is a small program that passes everything on. It keeps nothing.
- **The socket** lies in `~/Library/Application Support/Denkink`, readable for you alone. There is no port,
  so no web page can reach it.
- **The board stays the only one that writes.** Calls become entries like the ones that threads already
  put into `Shared::arrived` today when they have read an image, and the window is woken in the same way.
  From there they go the way of all changes, see "Changes".
- **You let them in.** The first time an agent of a new name knocks, the table asks: "scout wants to sit
  down." No program sits down by itself.
- **Is Denkink closed or no table open,** each tool says exactly that, in one sentence.

### Its tools

| Tool | Does |
|---|---|
| `table_look` | The topic, the round, who sits there and the cards with `id`, author, place and links. On request a picture of the table or of a part, with your sketches in it |
| `table_wait` | Waits up to 60 seconds for something new since the last look: a card, a comment, a new round, "order", the end |
| `card_add` | A card, `near` another one or free, with source. A comment if `on` is given |
| `card_change` | Title, text, source or color of a card, or text and color of something else, whoever made it |
| `card_connect` | An arrow between two cards, with a word on it if wanted |
| `card_remove` | Anything that is not locked |
| `move` | Puts things somewhere else together, also larger or smaller |
| `table_propose` | An order: groups with headings and the cards in them. Appears pale beside what is there |

- **An agent never gives coordinates.** It says "near this card" or "in this group", and Denkink finds a free
  place without covering anything. Models are bad at places, and Denkink knows what is there.
- **No tool for free drawing.** Boxes, arrows and texts are what models do well.
- **Everything at a table lies at one depth.** An endless zoom is good for people, but an agent would write
  letters that nobody finds.
- **An agent that has nothing to say says nothing.** The description of `table_wait` tells it so.

A session of Claude Code works as long as its turn lasts. It sits at the table by calling `table_wait` again
and again. If it leaves, its place turns gray and its cards stay.

### Rounds

| Round | People | Agents |
|---|---|---|
| Collect | write | write, up to five cards, face down for all others |
| Talk | comment, change, mark | comment, answer, improve their own |
| Order | take or refuse | one of them proposes |
| Work out | mark what counts | make flows and lists from the marked cards |

You move from round to round with one key, in any direction. Cards face down are not only covered: `table_look`
does not give them to other agents. Otherwise the second one repeats the first.

**Roles are texts, not programs.** You write one or two sentences for each seat, such as "You doubt. Say what has
to be true for this to work." Denkink brings four to choose from: scout, skeptic, orderer, stranger. Several
agents with the same role are of little use.

### Safety

- An agent has the rights that its own program has. Denkink gives it the table and nothing more. But an agent
  that may read the web and your table can carry something from one to the other. So the table says who sits
  there, and nothing private should lie on it that such an agent must not know.
- Text is shown as text. Addresses are opened only by your click, and Denkink loads nothing by itself: an agent
  brings images as data.
- Limits: 200 cards at a table, 5 in a round for each agent, images up to 10 MB, 8 seats.

## Criteria

Fixed before measuring, as in the phases before.

Foundation, with simulated participants:

| # | What | Criterion |
|---|---|---|
| A1 | All that one person does today, with the new way of changes | speed of frames and latency as in `PHASE5.md`, no slower than differs from run to run |
| A2 | Three others who each make ten changes per second in your view, 20,000 strokes | CPU and GPU p99 at most 8.3 ms |
| A3 | Latency of your stroke during that | no difference beyond that between two runs |
| A4 | You drag, choose or type while others change the same place | nothing falls out of your hand, no letter is lost |
| A5 | Undo at random with four participants, in `trial.rs` | nobody's undo takes back something of another |
| A6 | Window against a fresh drawing of the same document, in `trial.rs` | the same picture, as today |
| A7 | Size of the files in the table of `PHASE5.md` | at most 10 % larger |
| A8 | Quit and open again | every `id` the same |

Agents:

| # | What | Criterion |
|---|---|---|
| B1 | At rest with an open table and agents that wait | at most 0.5 % of one core |
| B2 | From the call of `card_add` to the card on the screen | at most 100 ms |
| B3 | Cards that cover others when they appear | none |
| B4 | Real use: three topics of your own, 20 minutes each, two agents | at least one card in each that you would not have written, and you open a fourth table without being asked to |

B4 decides about the agents. The others only say that it was a fair trial.

## Steps

1. **Ids and file version 5.** Nothing to see, but everything after it needs them. A7, A8.
2. **One way for all changes, and an undo for each.** The largest step: every tool of the board passes through it.
   The app does afterwards exactly what it did before. A1, A5, A6.
3. **Others on the board.** Participants, pointers, what is new, and the way into the renderer that leaves your hand
   alone. With simulated ones. A2, A3, A4.
4. **Cards by hand.** Useful without any agent.
5. **One agent.** (Built before step 4.) Socket, `denkink mcp`, `table_look`, `card_add`, `card_change`, `card_connect`, letting in.
   B1 to B3.
6. **The team.** Seats, roles, rounds, cards face down, `table_wait`, `table_propose`. Then B4.

Steps 1 to 3 change what drawings are made of. Each is finished only when `trial.rs` has run over it with
fresh numbers, about a minute in four processes at once, and the daily copies of drawings stay as they are.

## Built so far

### Step 1: ids and file version 5

- **Strokes, groups, layers and places have an id:** a participant of the drawing and a number that counts up. It never
  changes, and it is not given again after an undo or a deletion either. `key` is only the place in the order now, and what
  the renderer calls a stroke.
- **A drawing knows its participants** by a random number, which the app chooses at its first start and keeps in `settings`.
- **What stays the same stroke:** one with another color, shape, layer or place, the first piece of one that was cut, and the
  letters of a text that is typed anew. Copies and all other pieces are new.
- **Older files** get their ids when they are read, each time the same ones. They become version 5 when something is changed
  and saved. Versions before this one cannot read them after that.
- `trial.rs` looks after every step whether all ids are there, single and never given twice, whether undo and redo bring back
  the same ones, and whether they are the same after saving and reading.

| # | Result |
|---|---|
| A7 | At most 0.33 % larger: 1,650,904 to 1,656,399 bytes with 9,634 strokes, 7,784,700 to 7,783,140 with 20,000 generated ones. Writing takes as long as before, reading 1 to 2 % longer |
| A8 | The same in all random runs, and for a file of version 4 that is read again and again |

Two copies of one file that are both drawn on give the same ids to different strokes. That does no harm as long as
nothing is merged, and is for the next phase.

### Step 2: one way for all changes, and an undo for each

- **Every change is a step of one participant.** A tool shows what it does as it likes, puts the result into the drawing
  with `Board::put` and ends with `Board::note`. Layers, places and the paper go through `Board::change_doc`. What is only
  seen differently, such as a hidden layer, is no change. See `change.rs`.
- **A stroke has four parts:** whether it is there, where it belongs (order, layer, group, lock), its look and its
  shape. Each has a stamp that says who set it and when. So one can color what another moves, and each takes back only
  their own part.
- **Undo leaves out what somebody else has changed since.** If nothing of a step is left, it is the turn of the one
  before. A stroke that somebody else has changed does not go with the undo of its author. The letters of a text, and the
  pieces of a stroke that was cut, are only taken back together. A layer stays if there is something on it, and a group
  if an arrow of somebody else holds on to it.
- **The stamps are in memory only.** The file is the one of step 1. They get into it with the phase that merges, because
  before that nobody reads them.

| # | Result |
|---|---|
| A1 | Frames as before. 20,000 strokes, middle of three rounds, from the input to the end of the work of the GPU, before and after: zoom p50 1.08 and 1.09 ms, p99 3.0 and 3.3; pan 1.09 and 1.10, 4.0 and 4.3; drawing 1.31 and 1.31, 3.4 and 3.4. Measured without a window, because the screen was locked. A step that changes all 20,000 at once takes 1 to 8 ms longer than its 4 to 52 |
| A5 | `four_at_one_drawing`: four with all tools, who mostly change the same few strokes, and the test keeps books of its own on who made what. No undo took back something of another. Five mistakes built in on purpose were all found |
| A6 | The same picture in all runs |

The app does what it did: 1,920 random actions of one person, with the version before and this one, led to the same
drawing after every single one, with the same ids and the same order.

**Found on the way, and older than this phase:** from deep inside of a stroke, what lies below it was missing once that
stroke went away, by an undo, with its layer or to the back. It was only not shown, never lost. A new view did not
bring it back, opening the drawing again did. Corrected in `worlds.rs`.

### Step 3: others on the board

- **What others change is a `Deed`:** add, remove, shift, color, undo or redo, for strokes that are named by their id. It
  comes between two frames through `Board::let_others`, for at most 1.2 ms of each. See `board/others.rs`.
- **What is in the hand is left alone:** what you drag, bend, erase or type, and arrows that follow it. A change of it waits
  until you let go, and so does what its author does to the same thing after that. Everything else comes at once, also
  while you press. Changes of layers wait until nothing is held.
- **What is chosen stays chosen,** also if somebody changes it or moves layers.
- **The renderer has a way of its own for this,** `TileRenderer::take_in`. It ends no selection and no live stroke. A picture
  that is only shown once it is complete is waited for, because it would never be complete otherwise.
- **What is seen of others:** a pointer with the name, which goes away after 6 seconds at rest; a frame in the color of
  the author around what is new; a row of seats in the upper right corner, round for people and with corners for agents, with
  a sign where they are; and at the edge of the window how much is new there. A press on a seat or on such a number flies
  there. `O` hides all of it. The page of keys does not list it before there is anybody real.
- **An arrow finds its box again** when that goes back with an undo, also if somebody else has changed the arrow since.
- **Simulated others:** `denkink --others 3 --rate 0.5`. Your drawings are not touched then, and no file can be opened with it.
  With `--pictures FOLDER` they bring the images in there, write below what they are, and order them by the folders inside of it.
  After a rest they scatter them and begin again.

| # | Result |
|---|---|
| A2 | Met without a window: with 20,000 strokes in view, 2560x1600 pixels and three others with ten changes per second each, CPU p99 is at most 4.5 ms and GPU p99 at most 3.8 ms, at rest, while drawing and while panning |
| A3 | Not quite. In the window, two runs each with a recorded sketch: from the event to the screen at the median 24.6 ms alone and 24.9 with three others, which is no difference. The 95th percentile is 30 and 32 ms alone, and 32 and 37 with them. Frames longer than 8.3 ms were 14 instead of 2 of about 4,900, none was longer than 16.7. Ten changes a second from each is far more than agents make |
| A4 | `nothing_falls_out_of_the_hand`: two others change what is there while you use all tools, half of the time what you hold. In every frame the hand is compared before and after. In the last run, 46 drawings with 3,372 changes, 1,644 of them during a press or in a text, nothing was lost |

`nothing_flickers_while_others_work` looks at every single frame: your line stays while others change what is below it, and
what has changed does not go back for a moment. Eight mistakes built in on purpose were all found by these tests.

Not yet: when many tiles take long and others never rest, tiles far from the middle are late, because the nearest ones
always come first. Strokes that others have not finished yet are not shown, that is for the next phase.

### Step 5: one agent

Built before step 4, so that somebody real sits at the board soon. What step 4 has besides that is a card that people make by
hand.

- **A table is a part of the canvas** that `J` opens where one looks. What is chosen then is its topic. Agents see and change
  nothing outside of it.
- **If it is full, everything on it gets half as large,** all together and as it lies, also what you have drawn there. Its
  edge stays, nothing covers anything, and whoever wants to read goes closer. It is like another view and nobody's change: an
  undo works as before, only smaller. It waits while you hold or write something. 200 cards fit on a table of one window.
- **You talk to agents with an `@`** in any text on the table: `@scout`, or `@all`. After the `@` the names are offered. Only that
  reaches them as something said by you, in a field of its own. It counts only if you typed it here: not if it was pasted, and
  not if it stands on a card. Below the text one sees who has heard it, who is busy and who is not listening. An agent hears
  it only while it is at work or waits at the table. Denkink cannot wake one whose turn has ended.
- **You let them in,** by name, each time a table is open. Closing the table sends all of them away, and their cards stay.
- **A card is a group,** as planned: a frame, texts, an image. But who wrote it, its source and what it comments on are kept
  on its frame and not beside the layers. So undo, copies, erasing and files work without anything new. The title and the text are
  what is written there, also after you have changed it. A copy is yours.
- **The way in** is as drawn above: `denkink mcp --agent NAME`, a socket that only you can use and that exists only while a table is
  open, and the board as the only one that writes. It also works while another window covers this one.
- **Tools:** `table_look` (with a picture if wanted), `table_wait`, `card_add`, `card_change`, `card_connect`, `card_order` and
  `card_remove`. `table_wait` is from step 6, because without it an agent cannot stay. `card_order` puts cards into
  columns with headings, whoever wrote them, and `move` takes things somewhere else together.
- **After the first real talk** of two agents (90 cards about the meaning of life, both have written a report about it):
  `table_wait` returns only what is new, changed or gone, at most some 700 letters for a card instead of 42,000 for the whole
  table. An answer goes directly below its card if the next free place is far away, and cards of agents that lie there move down: in
  a replay of 90 cards, answers are 1.2 widths of a card away at the median and 1.9 for 90 % of them. Short arrows are no
  longer left out. Without a chosen topic, it is what stands largest there of the person. `table_look` can show what is
  around one card, and says who waits, works or is away.
- **Denkink can start agents itself,** with the Claude Code that is installed on this computer, and only if there is one. `+`
  beside the seats calls a scout, a skeptic, an orderer, a stranger or somebody one describes. A press on a seat shows what
  it does at the moment, and pauses, goes on or stops it. When the table or the app is closed, all of them end. At most
  four at once. Denkink still has no model and no key: they use the plan the person has signed in with there.
- **Or with opencode,** if that is installed. If both are there, `+` has a line "Start them with"; if only one is, that one is
  used and nothing is asked. `opencode acp` runs with a server of its own, so what Denkink sets holds for its agents only: the search and
  the table are allowed, all else is denied, and rules, skills and plugins of the person stay out. If opencode does not answer
  with exactly that agent, it is told nothing. Quick and Thorough choose how long it thinks if the model
  knows that. "Model" lists all that opencode has, with a field to search, and holds for those that are called afterwards; without a
  choice it is the one used there last. If a chosen one is gone, the agent says so and no other one takes its place. The talk is deleted from the list in opencode when the agent leaves. With a model from Claude
  Code, opencode starts that as well, which would keep a session for each agent in the history there. Those are cleared up too, when the
  agent leaves or at the next start: only the ones that began in a folder of our agents, which nobody else uses. MCP servers that the
  person has set up for opencode are started along, but cannot be used. Tried with version 2.5.1.
- **One sees that an agent is not stuck:** three dots below its seat go on while it starts, thinks or searches, and its panel
  says what it does and for how many seconds. No dots: it waits. Pale: it is paused. Red: something went wrong, and the panel says what.
- **Quick or Thorough,** beside the question who shall sit down: Sonnet with low effort, or Opus with high effort. Quick at first.
  It holds for those that are called afterwards, and the panel of each says which it is. One small task (one search, two
  cards), tried once: 8.8 s against 12.1 s, at list prices $0.033 against $0.046.
- **Such an agent has the search in the internet and the table, nothing else:** no commands, no files, no settings of projects. It
  does not wait with `table_wait`: Denkink calls it when the person says something to it, or when somebody comments on one of its
  cards. After five cards it ends its turn until the person has done something at the board.
- **A role of one's own** has a field for its name and one for what it does. It stays in the list, where it can be changed and
  deleted. The four that are there from the start cannot be deleted.
- **Agents can draw, not only write cards:** `sketch_add` and `sketch_change` for boxes, ellipses, lines, curves, arrows and letters of
  any size, with pen, marker or glow, color, fill and hatching. They draw on a sheet of their own, and Denkink finds the
  place for it. `mark` puts a circle, a line, a highlight, a cross, light or a frame with a word on what lies there already, also
  on what others wrote, without changing it. Cards can have a color.
- **Arrows can be bent:** with the hand (`D`), in the middle of the line. Pulled near one end and then near the other, it becomes
  an S, and pulled back it snaps straight. The bend stays when what the arrow holds on to is moved. With shift the hand moves
  the whole arrow as before. Agents have `bend` in `card_connect`. The file version stays the same.
- **Return sends** a text that is said to an agent with `@`, and shift with Return makes a new line in it. In all other texts Return
  makes a new line as before. While a name is being chosen, Return takes the first one, like Tab.
- **The table belongs to everybody.** Agents may change, move, color, order and take away everything on it, also what other agents
  or the person made: cards, texts, sketches and drawings by hand. Strokes that are close to each other are one drawing for them.
  They are told that the same can happen to their own work at any time, and that they do not put back what was changed.
  Only what is locked (`⇧⌘L`) stays as it is.
- **Agents know what the others do.** With everything they see, they are told who sits there, what for, what the person has asked
  each of them last and what each does right now ("works: searches for …"). A message to several of them says to whom else it went.
- **A message has a place.** With it an agent hears where it stands, what lies around it (up to eight things, the closest first,
  also drawings by hand, with side and color) and what the arrows of the person point at from there. So "color all of this red"
  means what is beside it. A picture of the place is one look away.
- **One waits for another one** with `wait_for`: it ends its turn and is called with what is new as soon as the others are done, or
  have stopped or gone. Its panel says "waits for scout" meanwhile. Nobody can wait in a circle. An agent that Denkink has not
  started does the same with `table_wait`.
- **A task that goes on** is said like anything else: "@designer from now on, make everything green that I draw". The agent takes it
  on with `keep_doing` and is called when others, people or agents, have changed something and it has been quiet for 4 seconds, at
  most every 15 seconds, or as often as the person has set in its panel. It ends with "stop", or with the `×` in its panel, where the task stands. Several agents can each have
  one, and they know of each other's. Without the person doing anything in between, each is called at most six times, so that two
  of them do not keep each other busy forever. With the switch that lets agents go on alone it is a hundred times.
- **Both switches are on at first:** images are loaded without asking, and agents go on after five cards. Whoever has set them
  keeps what they have set.
- **A role can go on as well.** "See what the others do and make it all look good" is meant for what comes later too, so the agent takes
  it on as such a task when it sits down. The same goes for a request about everything at the table. A question, or one thing to
  be made, is done once. While another agent still works, it has to be quiet for 10 seconds instead of 4.
- **Moving counts** for those who keep an eye on the table: they hear what others have put elsewhere, from where to where, and a
  designer puts a mess in order again, every time, until the person ends the task. For everybody else it is no news.
- **Every kind of mess is seen,** whoever makes it. A card whose frame is bent or askew says so to every agent, and `card_change` with
  only its id makes it whole again. Whoever keeps an eye on the table also hears what looks different than before, and which
  things a new drawing lies across. Only if it is their task to keep things in order may they take away a scribble of the
  person. What the hand holds at that moment is not gone for them.
- **By the clock** works in words as well: "every 30 seconds", "every ten minutes, three times", "at 8 pm". The agent makes numbers of
  it with `schedule`, and Denkink calls it when it is time. At most three for one agent, not more often than every 10 seconds.
  What is missed while it works or is paused is done once. After 20 times without the person doing anything it rests until
  they do. The panel shows each one with a `×`. All of it ends with the table.
- **How often an agent looks** is set in its panel, above Pause and Stop: `−` and `+` beside everything that it goes on doing, from
  10 seconds to 2 hours. An agent without such a task has the line "Looks again on its own", which is off. With `+` it begins
  to look, first at what has come since it was called last. It is only called if there is something new, and not while
  somebody still draws. "Regularly" in words does the same as before, and the time it takes can be changed there.
- **Whoever does nothing says why.** An agent that ends its turn without having changed anything writes one sentence, such as "there is
  no budget on the table that I could compare it with". It stands below the seats for 12 seconds, and in the panel of the
  agent until it is called again. Before, that looked as if it did not work.
- **What agents did can be taken back** with the button beside `+`, one change after the other, the last one first, whoever has
  done it. `U` still takes back only what the person did.
- **A message can be closed:** `×` below a text that was said to an agent takes it away, with the arrow of the answer. The
  answer stays, and `U` brings all of it back.
- **Images from the internet** go through `image_load`: only `https`, only public hosts, only images up to 10 MB. The person is
  asked each time, for agents from a terminal as well.
- **Two switches in the same panel,** both on at first: load images without asking, and go on without me after five cards.
- **Images come from files** that the agent has loaded with that, or itself if it was started in a terminal.

| # | Result |
|---|---|
| B1 | 0.1 % of a core with two waiting agents |
| B2 | 4 to 10 ms from the call to the answer, also while the window is covered. The card is on the screen with the next frame |
| B3 | None. Twenty cards of all sizes at one table, and 200 at another one, which gets smaller twice. The longest call took 21 ms |

To try it, with paper of its own that is only kept in a temporary folder:

```sh
target/release/denkink --try                       # J opens a table
claude --mcp-config target/scout.json              # "Sit down at the table and ..."
```

### Step 4: cards by hand

- **Written like a text.** `W` is the text tool, `W` once more the card tool. A click opens a card, its first line is the title, and
  what follows Return is the text below it. The frame grows with it. `⌘↩` begins the next card below, Escape ends it, and what is
  empty goes away. Cards below one that grows make room, in the same step.
- **Everything on a card can be opened again** with a click of either tool or a double click: cards of agents as well, turned ones, and
  those with an image, whose title is then a caption. A bent frame is straight again after a change. Whoever has written a
  card stays its author.
- **Notes become cards:** a button for chosen texts makes a card of each one, as large as its letters. Arrows stay with it.
- **On a table** they are as large as the others there. Agents see what is being written with title and text, and what is said
  with an `@` on a card reaches them. The `×` below takes a card of the person away, but not a card of somebody else.
- **One look for all cards:** `cards.rs` lays them out for agents and people, and `writing.rs` has everything that is typed.
- **Captions of images** become the title of their card. A trial with 101 images had 99 captions as cards of their own, some far
  away from their image, until the table was full with 200 cards.

Not yet: rounds with their limit of five cards (the description of the tools only asks for it), roles, cards face down, and that a
card you have changed becomes yours.

## The next phase: people

Only a sketch. It is planned when part A stands and has been measured.

| What | How it could go |
|---|---|
| Connection | iroh, from Mac to Mac, without a server that sees the drawing |
| Merging | Changes with ids are the base. Without one board that puts them in order, a rule has to give everybody the same result: which change counts, where a stroke lies in the order, what becomes of a thing that one moves and another deletes. A finished CRDT library or one of our own is the first decision there |
| File | The drawing plus the changes that others have not seen yet, and when these may be forgotten |
| Coming back | Work without a connection, send what is missing, images last and only once |
| Strokes while they are drawn | Points in small packets beside the document. If some are lost, nothing happens: the finished stroke comes as a change |
| Latency | Yours at once. The strokes and pointers of others a little later but smooth, drawn between the packets instead of jumping |
| Invitation | Bound to one computer, ends by itself, for reading or for writing, and can be taken back |
| Somebody without a Mac | Not solved. The app runs on macOS only |

What is prepared for it in this phase: ids without agreement, changes with authors, participants, places in the order
between neighbours, and the measurements with simulated others.

## To decide

1. **First the week of phase 5.** Its rule is that what was missed on two days comes before everything else.
   Proposal: keep it. Steps 1 and 2 touch the drawings themselves and should not disturb a week that counts
   lost drawings, so they begin on a branch, and the app of daily use stays as it is.
2. **Cards as groups, with their fields in `Doc`.** Proposal: yes. The other way, a new kind of thing for the
   renderer, would have to learn choosing, search and export all over.
3. **No merging in this phase.** Proposal: as long as one app writes, it puts all changes in order. Ids and changes are
   made so that merging can come on top. The other way: choose a CRDT library now and build the document on it.
   Then nothing is changed twice, but it decides about memory and speed before there is a second person. A day of
   trying one with 100,000 strokes would show what it costs, and belongs before step 2.
   Tried since then: [no library, ids and stamps of our own](trials/crdt/README.md).
4. **Only while the window is open.** Proposal: yes, for this phase. See "Later".
5. **Who pays for the agents.** They run in your own programs, with your plan. Denkink shows how many cards each has
   written, but cannot know what they cost.

## Later

- **While you are away.** A board without a window that keeps the drawing, an area "New" for what agents found,
  tasks with an end and a limit, and one card when you come back: this is new, this is unclear, this is
  yours to decide. It needs the board to be split from the renderer, which it calls almost everywhere today.
- **People and agents of other people, over Klopf.** Klopf knows who Ben is, whether his agent may answer you, and brings the
  invitation. Ben's agent then sits at the table as `ben/research`. The field `author` is ready for it.

## Not in this phase

Network and invitations, Klopf, a server, a model inside of Denkink, free drawing by agents, voting, other systems than macOS.
