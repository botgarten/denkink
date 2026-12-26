# Phase 9: contacts, and coming together with one tap

The measure for everything here: **as few steps as possible, on the Mac and on the phone.** Whoever has drawn together
once needs no link, no clipboard and no knocking any more.

Drawings still go from one device to the other. There is no web page and no server of our own.

## What it is

| | before | with this |
|---|---|---|
| Invite somebody known | share, copy, send with another app, let in | tap their name |
| Come | copy the link, open the panel, paste, join, wait | tap "Join" |
| Invite somebody for the first time | as above | the panel, one button, and whoever comes first is in |
| The next day | everything again | nothing: open the drawing |

### Contacts

- Whoever draws with one becomes a contact by itself, with their name and what device it is.
- The panel shows who has Denkink open. A tap on a name shares the drawing, if it is not shared yet, and invites them.
- At the other end a question comes up at the top of the window. "Join" is all it takes: contacts do not knock.
- An invitation to somebody who is not there waits, as long as the drawing is shared, and comes up when they are.
- A contact can be removed: they do not see any more when one is there, leave a session that is on, and have to knock
  again. Blocked, they cannot even knock. They are not told. What was drawn together stays with both.
- "Appear offline" hides one from all contacts.

### Coming back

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

### Writing in the same text

Several can write in one text or on one card at the same time. Everybody sees each letter as it is written, also of a
word that the keyboard of a phone is still at, and the carets of the others in their colors. Their names are at them
for three seconds after they have written something; later they would only hide the line above.

- Every letter has a place between two others that stays the same for all (`core/src/script.rs`). So it does not matter
  in which order letters arrive, and nothing that somebody writes takes away what somebody else writes.
- The host knows who writes in which text. One of the writers holds the pen: only their strokes go into the drawing,
  and they say what the whole text looks like. When they end, the pen goes to the next one.
- If the line breaks, each goes on alone, and what both have written comes together when it is back. If whoever holds the
  pen is gone for good, the host finishes the text.
- The field on a phone takes what others write once the keyboard has finished its word. Until then it is only on the
  canvas, or the keyboard would lose the word.

It needs the new version on both sides. With an older one it is as before: the last one who writes wins. Taking back what
several have written is up to whoever held the pen at the end. Questions to agents are written by one person alone.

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

### What the servers of iroh see

As before: which addresses talk to each other, when and how much, but not what. New: the identity stays the same, so they
could recognise a device. Nothing of it is sent as long as there are no contacts, or while one appears offline. Somebody
who was removed and has changed their app could still find out that a device is reachable, but nothing else.

## Steps

Step 1 is built. Tried between two apps on one computer, and between two identities over the internet: 0.9 s until both saw
each other. Not tried yet: a Mac with a phone, and a phone that changes its network.

Of steps 2 and 3, this is built as well: the invitation as a file (`Mia invites you.denkink`), the first one who comes
with it is in, and whoever opens it goes there at once, unless a session is on or they have no name yet. WhatsApp on the
phone hands files of Denkink on, tried with a drawing. The picture in a chat belongs to WhatsApp, so no app can put its
own there. It said "bin" because Android did not know the type, so the files have types of their own now
(`application/vnd.denkink.…`). What WhatsApp makes of these has not been seen yet.

The QR code is built. The system of the Mac reads it from pictures of both apps, and 92 others in all sizes. Not tried
yet: whether the camera of the POCO opens a link of Denkink. If it does not, the app needs a scanner of its own.

Step 4 is built. Tried between two phone apps on one computer, which close the drawing, draw on alone, begin anew and call
each other, and with random changes, old copies and lost files in between. Not tried yet: between two devices, and the
whole way in the window of the Mac, which only shares the parts below it with the phone. Saving takes longer for that
where one draws: 1 ms with 10,000 strokes and 7 ms with 50,000, only in pauses.

1. **Identity and contacts:** the key, the list, who is there, inviting, removing and blocking.
2. **One tap for the first time:** one button that shares and copies or sends. The first one with an invitation is let in,
   everybody else knocks. A link that is opened leads right into the drawing.
3. **The first meeting without a link in a browser:** a QR code on the Mac, a small file with the invitation for WhatsApp
   and the like, and devices in the same network that see each other. To be tried on the phone first: whether WhatsApp
   hands the file to Denkink, and whether Android lets devices find each other in the network.
4. **Coming back:** drawings that were shared are marked in the overview, and go on by themselves when both are there.

Not planned: waking a phone whose Denkink is closed. That needs a server that pushes.

## The key for signing

Android only installs an update that is signed with the same key as the app that is there. Until now that was the key for
testing that every Android tool makes on a computer. If it were lost, no update could be installed any more, and with the
app its identity and its drawings would go.

`app/android/key.sh` makes one of our own. The person it belongs to runs it, chooses its password and keeps both outside
of the Mac as well. The password is in the keychain, and `app/android/sign.sh` gets it from there. Neither is in the
project.

Nothing has to be installed anew for that: with `build.sh --from-test-key` the old key vouches for the new one, which
Android accepts from version 9 on. The POCO took it as an update like any other, with its drawings and contacts still
there. All phones have that version now, so it is not needed any more, and apps for others should not have it.
