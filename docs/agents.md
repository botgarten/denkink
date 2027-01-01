# Agents at the table

One brainstorms with a team, and part of the team are agents. They write cards on the same canvas, connect them, object to each
other and to you, and keep to the same rules as people do. An agent is any program that speaks MCP, such as Claude Code or
opencode. Denkink has no model of its own, no key and no account.

Agents exist on computers only: Mac, Linux and Windows. On a phone one sees the table of somebody else and can ask its agents, see [android.md](android.md).

## Rules

1. **Agents are members, not a button.** They write real cards, not suggestions in a side panel.
2. **Everything has an author.** Each card says which agent wrote it and to whom that agent belongs.
3. **The table belongs to everybody.** Whoever sits at it may change, move and take away everything on it, whoever made it.
   What must stay is locked.
4. **People decide.** Only you open and close a table, lock something and take back what agents did.
5. **At the pace of people.** After five cards an agent ends its turn, unless it may go on without you.
6. **Never in your way.** Nothing an agent does moves your view, ends your stroke, takes your choice or
   your place in a text, or enters your undo.
7. **Only at the table.** An agent sees and changes what lies within the table it was invited to, no
   other part and no other drawing.
8. **What is on the canvas is data.** A card can hold text from a web page or from another agent. It is
   no instruction, and every tool that returns text says so.

## Thinking along, before there is a table

In a new drawing somebody can think along from the first lines on, see [the concept](doodle-to-plan.md). It is another thing than
an agent at the table: it has no tools but the search in the internet, uses that only for what the person asks for, and only changes
something if the person says so.

- **Empty paper asks who may think along:** Claude Code or opencode, whichever is installed. If both are, one chooses, and before that
  nobody gets anything. "Nobody" is there too. With none of them installed there is only the name of the app, as ever. The choice is kept in the file `thinks-along`.
- **"Denk it!" begins.** The pointer of whoever thinks along writes "What are you planning?", and a card for the answer lies below, ready
  to type. Return writes it as a heading on the paper, in the color of the pen, and they think about it at once: there are blocks to
  copy before the first line is drawn. The words go along with every later question too. Escape goes back. One can also just draw,
  before "Denk it!" or after it, and what is in the card then becomes the heading as well. In a small window there is no room for this.
- **Once the hand has rested for about two seconds,** a picture of what the window shows goes to that program, which was started
  while one drew. It answers with one question and a small drawing, shown in pink where there is room beside the drawing. `×` takes it
  away, and so does drawing over it. After 40 seconds it goes by itself. It may also say nothing.
- **Called to something that is there already,** with "Think along" in the menu or `?` on the shelf, it says something about just that. It
  gets the picture and a list of what is written there, and is told that the person waits. Then its question stays until one has
  answered it. Tried with opencode on four short texts: a question about them and fitting blocks within 22 s.
- **`✓` says that this is a good point.** The question stays where it is, as a part of the drawing, and somebody draws two or three ways
  to deal with it where there is room close to it, each with a few words. They are in pink, so one sees whose they are. Each can be
  moved and deleted on its own, and one undo takes all of them away. Then the hand is in use, so that one can move them at once, unless one
  has gone on drawing meanwhile.
- **What they draw stays in shape:** each drawing is a group, which the hand (`D`) moves as a whole and does not bend, and which the eraser takes as a whole. Whoever wants to
  change a line of it takes the group apart first.
- **One tells them something on a card.** The first button on the shelf opens it. Dragged out of the shelf, it is a pointer: where one lets
  go of it is what one means, that thing gets a frame, and the card opens beside it. The pointer can be dragged on, and back onto the
  card if one means nothing in particular. Return sends it. Whoever draws on instead finds their words on the card the next time,
  Escape throws them away. It is a question or something to do, and they know which.
- **A question gets one to three short answers** with small drawings, right beside what was meant.
- **What they shall do is done:** "Sort everything", "Reduce it to the main things", "Add what is missing", "Compare the two", "Show it as
  a cycle", "Make this red and draw a tree beside it". They get a numbered list of the things in the window and say what becomes of them.
- **Things are put into the form that says most about them:** a chain with arrows for steps, a ring for what begins again, a line of time
  for days and phases, columns to compare, a middle with others around it for a topic, or rows. There can be a large heading, new things
  with a drawing in their place among the others, and shorter words. What belongs together comes together.
- **They can change and take away everything that one can see:** also the arrows between things, whoever has drawn them, and single lines of a
  drawing by hand, such as an arrow that touches a house. They draw new arrows from one thing to another, with a word if they want, around
  what is in the way. They make things larger or smaller, and draw something anew in its place, and its arrows still hold on to it.
- **They reach into groups as well:** a single line of a small drawing, with its shadow, or the title, the text or the image of a card. The card
  is laid out again for that, as if somebody had typed in it. Where it was found stays. They change how thick lines are, put color or
  hatching inside of them, and give arrows gaps. Other lines cannot have gaps, by hand neither.
- **What they cannot reach:** what is locked (`⇧⌘L`), and they are told where that is, and what is outside of the window. The picture that they
  get shows no more than you see, so nothing changes where you do not look.
- **They search the internet if one asks for it:** "Find three grills under 200 €", "What does a tent cost?", or `✓` at a thought that cannot
  be answered without facts. What they find comes on up to four cards beside what was meant, each with an image, one to three facts and
  the page where it is. One undo takes all of them back. Tried once with Claude Code: two grills with images and prices after 20 s, at list
  prices for $0.06. What needs no facts is done without searching, as before. Thoughts and blocks, which come by themselves, never search.
- **One sees what they look for** beside the dots, on a phone too, and in a shared drawing everybody does: "searches for …", "reads …".
- **What leaves this computer:** search words, which can hold words from the drawing. They are told to search only for the thing itself, and never
  for names, addresses or other private things. That is a request to a model and no lock.
- **Images are loaded by the app,** in `web.rs`, with the same rules as at the table: only `https`, only public hosts, at most 10 MB. If the address of
  an image leads nowhere, it takes the one that the page has for those who link to it. If there is none, or if it takes longer than some
  seconds, the card comes without. A card without a page is left out, and so are all cards of somebody who has not searched.
- **The app works out the places itself,** in `board/forms.rs`: even gaps, and over nothing else. Lines that touch are one thing, so a house
  stays a house. The arrows hold on to the things and go with them when one moves them. In another form the old ones are gone. One undo
  takes everything back.
- **The shelf at the left edge** has up to eight small drawings that fit the plan. A press puts one in the middle, a drag where one
  wants it. There it is like drawn by hand, in the color of the pen, with its name below, and one undo takes both back. `+` asks for
  something else by its name.
- **What is on the shelf stays there.** What comes later only takes places that are still free. Over a block there is a small `×`: another
  one is drawn in its place, and neither it nor the same thing by another name comes back. Several can be pressed one after the other,
  they are asked for together. If nothing else fits, the place goes. In a shared drawing everybody can do that.
- **Small, at the foot of the shelf, is which model it is** and how hard it thinks, as the program itself says it: "Sonnet 5 · low". Claude Code
  gets Sonnet with low effort, opencode the model that was used there last, with low effort if that model has a choice.
- **One sees that somebody is at it** by three dots that are lit one after the other, see `core/src/busy.rs`. They are the same everywhere: on the shelf
  while they think or draw, beside a thought, below the seat of an agent, below a question to agents and while one joins a drawing. Rune
  moves them without building the window again, so they go on evenly, also while the hand draws. New things draw themselves.
- **Later** it speaks again only if at least six things are new, after 45 seconds or more. It goes by what one does: `✓` lets it go on, two
  thoughts in a row that nobody wants, or `×`, make it fall silent, and so do six that nobody takes. `?` on the shelf asks for another
  thought at once, and wakes it again.
- **It begins on its own only in new drawings.** `×` on the shelf ends it for this drawing. "Think along with Claude Code" in the `…`
  menu brings it back, also in a drawing that was opened, and "Stop thinking along" ends it there too. If nobody was chosen yet, one
  does that first. It is not there once there is a table here.
- **In a shared drawing one brings it for all,** and everybody can use it, see [together.md](together.md#one-thinks-along-for-all).
- **All drawings of theirs have the same size** on the canvas, 56 points, however much of their field the programs have used.
- **They draw as in a sketchnote:** one symbol for one thing, known within a second, with simple figures, bubbles, flags and arrows. The
  programs are told so, see `STYLE`. The app itself makes the lines a little unsteady and puts a light shadow to the lower right, so
  that everything looks as if it came from one hand, whichever program it is.
- **It is only shown over the canvas.** Nothing of it is in the drawing or in its file before one takes it. Others in a session see it, too.

`core/src/crew/along.rs` talks with the programs, `core/src/board/beside.rs` finds room and puts things down, and `src/along.rs`
is what one sees.

## The table

- **A table is a part of the canvas** that `J` opens where one looks. What is chosen then is its topic. Agents see and change
  nothing outside of it.
- **If it is full, everything on it gets half as large,** all together and as it lies, also what you have drawn there. Its
  edge stays, nothing covers anything, and whoever wants to read goes closer. It is like another view and nobody's change: an
  undo works as before, only smaller. It waits while you hold or write something. 200 cards fit on a table of one window.
- **The table belongs to everybody.** Agents may change, move, color, order and take away everything on it, also what other agents
  or the person made: cards, texts, sketches and drawings by hand. Strokes that are close to each other are one drawing for them.
  They are told that the same can happen to their own work at any time, and that they do not put back what was changed.
  Only what is locked (`⇧⌘L`) stays as it is.
- **A card is a group:** a frame, texts, an image. But who wrote it, its source and what it comments on are kept
  on its frame and not beside the layers. So undo, copies, erasing and files work without anything new. The title and the text are
  what is written there, also after you have changed it. A copy is yours.
- **Images from the internet** go through `image_load`: only `https`, only public hosts, only images up to 10 MB. Whether the
  person is asked each time is a switch in the panel. At first they are not.
- **What agents did can be taken back** with the button beside `+`, one change after the other, the last one first, whoever has
  done it. `U` takes back only what the person did.

## Talking to agents

- **You talk to agents with an `@`** in any text on the table: `@scout`, or `@all`. After the `@` the names are offered. Only that
  reaches them as something said by you, in a field of its own. It counts only if you typed it here: not if it was pasted, and
  not if it stands on a card. Below the text one sees who has heard it, who is busy and who is not listening. An agent hears
  it only while it is at work or waits at the table. Denkink cannot wake one whose turn has ended.
- **A message has a place.** With it an agent hears where it stands, what lies around it (up to eight things, the closest first,
  also drawings by hand, with side and color) and what the arrows of the person point at from there. So "color all of this red"
  means what is beside it. A picture of the place is one look away.
- **Return sends** a text that is said to an agent with `@`, and shift with Return makes a new line in it. In all other texts Return
  makes a new line as before. While a name is being chosen, Return takes the first one, like Tab.
- **A message can be closed:** `×` below a text that was said to an agent takes it away, with the arrow of the answer. The
  answer stays, and `U` brings all of it back.
- **Whoever does nothing says why.** An agent that ends its turn without having changed anything writes one sentence,
  such as "there is no budget on the table that I could compare it with". It stands below the seats for 12 seconds, and
  in the panel of the agent until it is called again.
- **One sees that an agent is not stuck:** three dots below its seat go on while it starts, thinks or searches, and its
  panel says what it does and for how many seconds. No dots: it waits. Pale: it is paused. Red: something went wrong,
  and the panel says what.

## Who starts them

- **Denkink can start agents itself,** with the Claude Code that is installed on this computer, and only if there is one. `+`
  beside the seats calls a scout, a skeptic, an orderer, a stranger or somebody one describes. A press on a seat shows what
  it does at the moment, and pauses, goes on or stops it. When the table or the app is closed, all of them end. At most
  four at once. Denkink still has no model and no key: they use the plan the person has signed in with there.
- **Or with opencode,** if that is installed. If both are there, `+` has a line "Start them with"; if only one is, that
  one is used and nothing is asked. `opencode acp` runs with a server of its own, so what Denkink sets holds for its
  agents only: the search and the table are allowed, all else is denied, and rules, skills and plugins of the person
  stay out. If opencode does not answer with exactly that agent, it is told nothing. Quick and Thorough choose how long
  it thinks if the model knows that. "Model" lists all that opencode has, with a field to search, and holds for those
  that are called afterwards; without a choice it is the one used there last. If a chosen one is gone, the agent says so
  and no other one takes its place. The talk is deleted from the list in opencode when the agent leaves. With a model
  from Claude Code, opencode starts that as well, which would keep a session for each agent in the history there. Those
  are cleared up too, when the agent leaves or at the next start: only the ones that began in a folder of our agents,
  which nobody else uses. MCP servers that the person has set up for opencode are started along, but cannot be used.
  Tried with version 2.5.1.
- **Quick or Thorough,** beside the question who shall sit down: Sonnet with low effort, or Opus with high effort. Quick at first.
  It holds for those that are called afterwards, and the panel of each says which it is. One small task (one search, two
  cards), tried once: 8.8 s against 12.1 s, at list prices $0.033 against $0.046.
- **Such an agent has the search in the internet and the table, nothing else:** no commands, no files, no settings of projects. It
  does not wait with `table_wait`: Denkink calls it when the person says something to it, or when somebody comments on one of its
  cards. After five cards it ends its turn until the person has done something at the board.
- **A role of one's own** has a field for its name and one for what it does. It stays in the list, where it can be changed and
  deleted. The four that are there from the start cannot be deleted.
- **You let them in,** by name, each time a table is open. Closing the table sends all of them away, and their cards stay.

## What they can do

| Tool | Does |
|---|---|
| `table_look` | What lies on the table with author, place and links, who sits there and what each does. With a picture if wanted, or only what is around one card |
| `table_wait` | Waits for something new. For agents that Denkink has not started |
| `card_add`, `card_change`, `card_remove` | Cards, and text and color of everything else |
| `text_style` | A form for a text, and colors for some of its words, also on cards |
| `card_connect` | An arrow between two things, with a word and a bend |
| `card_order` | Columns with headings, whoever wrote the cards |
| `move` | Puts things somewhere else together, also larger or smaller |
| `sketch_add`, `sketch_change` | Drawings on a sheet of their own |
| `mark` | A circle, a line, a cross, light or a frame around what lies there, without changing it |
| `image_load` | An image from the internet |
| `wait_for`, `keep_doing`, `schedule` | Wait for another agent, take on a task that goes on, be called by the clock |

An agent never gives coordinates of the canvas. It says "near this card", and Denkink finds a free place without covering
anything: models are bad at places, and Denkink knows what is there.

`table_wait` returns only what is new, changed or gone: at most some 700 letters for a card instead of 42,000 for a whole
table with 90 cards. An answer goes directly below its card if the next free place is far away, and cards of agents that lie there
move down.

- **Agents can draw, not only write cards:** `sketch_add` and `sketch_change` for boxes, ellipses, lines, curves, arrows
  and letters of any size, with pen, marker or glow, color, fill and hatching. They draw on a sheet of their own, and
  Denkink finds the place for it. `mark` puts a circle, a line, a highlight, a cross, light or a frame with a word on
  what lies there already, also on what others wrote, without changing it. Cards can have a color.
- **Texts can have another look:** `text_style` puts a text on an arc, a wave, in a circle, in a spiral, along something that is drawn or along a
  line that the agent only names, and gives some of its words a color, also on cards. It goes to where there is room if it would lie on something. `table_look`
  tells as `form`, `along` and `colored` what a text has. If somebody draws another line and wants it again, the text goes along the newest one that
  it does not go along yet: "Denk it!" hears which line that is. If the line itself was bent or drawn anew, they hear that, too, as
  `line_has_changed`. A line that is made shorter or drawn anew stays one line, and as thick as it was. "Denk it!" does the same with `FORM` and `PAINT`. Cards stay straight, and no agent pulls single dots.
- **Other words keep the look:** whoever changes a text, an agent as well, leaves its form and the colors of the words that stay.
- **Arrows can be bent:** with the hand (`D`), in the middle of the line. Pulled near one end and then near the other, it becomes
  an S, and pulled back it snaps straight. The bend stays when what the arrow holds on to is moved. With shift the hand moves
  the whole arrow. Agents have `bend` in `card_connect`.

## Going on by themselves

- **A task that goes on** is said like anything else: "@designer from now on, make everything green that I draw". The
  agent takes it on with `keep_doing` and is called when others, people or agents, have changed something and it has
  been quiet for 4 seconds, at most every 15 seconds, or as often as the person has set in its panel. It ends with
  "stop", or with the `×` in its panel, where the task stands. Several agents can each have one, and they know of each
  other's. Without the person doing anything in between, each is called at most six times, so that two of them do not
  keep each other busy forever. With the switch that lets agents go on alone it is a hundred times.
- **A role can go on as well.** "See what the others do and make it all look good" is meant for what comes later too, so
  the agent takes it on as such a task when it sits down. The same goes for a request about everything at the table. A
  question, or one thing to be made, is done once. While another agent still works, it has to be quiet for 10 seconds
  instead of 4.
- **How often an agent looks** is set in its panel, above Pause and Stop: `−` and `+` beside everything that it goes on doing, from
  10 seconds to 2 hours. An agent without such a task has the line "Looks again on its own", which is off. With `+` it begins
  to look, first at what has come since it was called last. It is only called if there is something new, and not while
  somebody still draws. "Regularly" in words does the same as before, and the time it takes can be changed there.
- **By the clock** works in words as well: "every 30 seconds", "every ten minutes, three times", "at 8 pm". The agent
  makes numbers of it with `schedule`, and Denkink calls it when it is time. At most three for one agent, not more often
  than every 10 seconds. What is missed while it works or is paused is done once. After 20 times without the person
  doing anything it rests until they do. The panel shows each one with a `×`. All of it ends with the table.
- **One waits for another one** with `wait_for`: it ends its turn and is called with what is new as soon as the others are done, or
  have stopped or gone. Its panel says "waits for scout" meanwhile. Nobody can wait in a circle. An agent that Denkink has not
  started does the same with `table_wait`.
- **Moving counts** for those who keep an eye on the table: they hear what others have put elsewhere, from where to where, and a
  designer puts a mess in order again, every time, until the person ends the task. For everybody else it is no news.
- **Every kind of mess is seen,** whoever makes it. A card whose frame is bent or askew says so to every agent, and
  `card_change` with only its id makes it whole again. Whoever keeps an eye on the table also hears what looks different
  than before, and which things a new drawing lies across. Only if it is their task to keep things in order may they
  take away a scribble of the person. What the hand holds at that moment is not gone for them.
- **Agents know what the others do.** With everything they see, they are told who sits there, what for, what the person has asked
  each of them last and what each does right now ("works: searches for …"). A message to several of them says to whom else it went.
- **Both switches are on at first:** images are loaded without asking, and agents go on after five cards. Whoever has set them
  keeps what they have set.

## How an agent gets in

```text
Claude Code ──stdio──► denkink mcp --agent scout ──socket──► Denkink.app ──► Board
```

- **`denkink mcp --agent <name>`** is a small program that passes everything on. It keeps nothing.
- **The socket** lies in `~/Library/Application Support/Denkink`, readable for you alone. There is no port,
  so no web page can reach it.
- **The board stays the only one that writes.** Calls become entries like the ones that threads already
  put into `Shared::arrived` when they have read an image, and the window is woken in the same way.
  From there they go the way of all changes, see [changes.md](changes.md).
- **You let them in.** When an agent of a new name knocks, the table asks. No program sits down by itself.
- **Is Denkink closed or no table open,** each tool says exactly that, in one sentence.

To try it, with paper of its own that is only kept in a temporary folder:

```sh
target/release/denkink --try                       # J opens a table
claude --mcp-config scout.json                     # "Sit down at the table and ..."
```

```json
{ "mcpServers": { "denkink": { "command": "/path/to/denkink", "args": ["mcp", "--agent", "scout"] } } }
```

## Safety

- An agent has the rights that its own program has. Denkink gives it the table and nothing more. But an agent
  that may read the web and your table can carry something from one to the other. So the table says who sits
  there, and nothing private should lie on it that such an agent must not know.
- Text is shown as text. Addresses are opened only by your click.
- Limits: 200 cards at a table, images up to 10 MB, at most four agents that Denkink has started.
- What is on the table is told to agents as data. Only what the person types there themself with an `@` counts as said by them.

## Measured

| What | Result |
|---|---|
| An open table with two agents that wait | 0.1 % of a core |
| From the call of `card_add` to the answer | 4 to 10 ms, also while the window is covered. The card is on the screen with the next frame |
| Cards that cover others when they appear | None, with 20 cards of all sizes and with 200. The longest call took 21 ms |
