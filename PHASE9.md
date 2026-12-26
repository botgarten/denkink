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
| The next day | everything again | tap their name |

### Contacts

- Whoever was let in, and whoever let one in, becomes a contact by itself, with their name and what device it is.
- The panel shows who has Denkink open. A tap on a name shares the drawing, if it is not shared yet, and invites them.
- At the other end a question comes up at the top of the window. "Join" is all it takes: contacts do not knock.
- An invitation to somebody who is not there waits, as long as the drawing is shared, and comes up when they are.
- A contact can be removed: they do not see any more when one is there, leave a session that is on, and have to knock
  again. Blocked, they cannot even knock. They are not told. What was drawn together stays with both.
- "Appear offline" hides one from all contacts.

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
