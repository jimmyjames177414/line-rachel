# The details

Back to the [README](../README.md).

## Update, remove, check

To update, run a newer setup. It asks the running app to quit first. Only version 0.3.0 has to go by hand: it was called Line Rachel, and you remove it under **Settings > Apps**.

To remove it, use **Settings > Apps** in Windows. Your settings in `%APPDATA%\Talk It Done Desktop` and your keys stay. `talk-it-done-desktop key anthropic` with an empty line removes a key.

`talk-it-done-desktop check` in a terminal says what is ready and what is missing.

## Files

She can move one file at a time into another folder, under the same name. Only between your own Desktop, Documents, Downloads, Pictures, Music and Videos, only on the same disk, and never over a file that is there.

She asks before she does. One yes counts for every move in that task, until she asks you something else. Moving a file into OneDrive or out of it has a question of its own, because people you share it with may notice.

## Typing

After typing, the AI is told to stop there. Save, Send and the like are only for when you ask for exactly that.

## Other windows

At first the AI gets only the window in front. When the task needs more, it can ask for two things:

- **The list of open windows:** for each one the program, the title, whether it is in front, in view, behind others or minimised, and on which screen it is.
- **The text of one of them,** up to 12,000 letters. The window stays where it is, and the panel says "Reading" and its title.

Banks, payment pages and password managers are left out, and the AI is only told that something was. In a browser she looks at the address of the page for that, and a tab with the name of a bank isn't on the list of buttons. A browser that is covered all over sometimes doesn't tell its address or its text. Then a title with the name of a bank is enough to leave it out, and to read any other page she brings it to the front first.

What was only read can't be pressed. For that the window comes to the front first, and from there on every rule holds as always. A page, a mail or a document in another window counts as read, so she asks before she acts on it somewhere else. And when a page was read before, everything she takes from another window is asked about, too: the page may have sent her there.

`talk-it-done-desktop windows` in a terminal prints the list, the way the AI gets it. `talk-it-done-desktop look` does the same for the window in front.

## Pictures

The AI works with names and texts. When they can't answer you, it can ask for a picture of a window: what a photo or a chart shows, a colour, how something looks, or a program that Windows can't name anything in. You don't ask for it, and you aren't asked each time. The panel says "Looking at a picture of" and the title.

- **One window, never the screen.** The window draws itself for the picture. What lies over it or beside it isn't in it.
- **The window is read first.** If it is or may be a bank, a payment page or a password manager, no picture is taken. A name in the title is enough for that. Right before and right after the picture, the app looks through the whole window for what is private. If the two don't agree, or there is too much to look through, the picture is thrown away.
- **Painted black:** password fields, texts that look like a password, a key or a card number, and in a browser the tab of a bank. Only where Windows tells that it is there: a number inside a photo stays, and so does one that a page cuts into pieces. Where a long text can't be read whole, the whole field is black.
- **Once.** It goes to the AI with one question. The app keeps it in memory until then, and doesn't write it to the disk. What the service does with it is up to the service you chose.
- **It can't give orders.** After a picture she asks before she acts anywhere else, as after reading a page. And she can't press what is only in a picture.

`"pictures": false` in the settings turns it off. With a model that only reads, it doesn't work.

## Show me

Sentences that begin with "show me how", "show me where", "where is", "where do I", "how do I" or "point to" only point.

After each press the AI gets the new list of buttons, at most 20 times. It ends at the last button, with Esc, or when nothing happens for 90 seconds.

## Circle something

"Circle the total", "highlight the part about opening hours": her line goes around it, follows it when you scroll, and leaves after twelve seconds, with Esc, or when the window changes. It works for everything in the window in front that has a name or a text.

## Raise a hand

Switch it on with **Raise a hand to talk (camera)** in the menu of the icon by the clock, or with `"raise_hand": true` in the settings. The panel says which camera is on.

- **What counts:** an open hand, the palm or the back of it, with the fingers up. It takes about half a second. Two notes up tell you that she listens.
- **When it ends:** the hand is down, or a fist, for most of a second. While you talk it may lean and move. What was heard is then done, as if you had let go of F9. That also holds when you raised your hand without meaning it, so switch this off when you talk with somebody in the room.
- **What doesn't count:** a hand that holds a phone or a cup, points, or shows a thumb. A hand that was there when the camera started has to go away first. After a minute she stops listening and does nothing with what she heard. If a poster with a raised hand hangs in view, turn the camera: every time somebody walks past it, it counts as a new one.
- **While she works on something it does nothing.** It doesn't stop her, and when she asks for a yes, only the key counts. To stop her, press Esc or hold F9.
- **In a call it does nothing.** As long as another program on this PC is using the microphone, she leaves your hand alone and the panel says so once. If a call begins while your hand is up, she does nothing with what she heard. F9 works.
- **Other programs can use the same camera** at the same time. She never takes it for herself.
- **Which camera:** one that is plugged in goes before the one in the PC, and both before one that a program makes up, such as for streaming. For another one, put a part of its name in the settings, `"camera": "Logitech"`, and start the app again.
- **If the camera goes away** while your hand is up, she stops listening and does nothing with what she heard. She looks for a camera again every few seconds.
- **Your pictures:** they stay in memory until the next one comes. Nothing about them is written down, not even that a hand was up.

`talk-it-done-desktop hand` in a terminal watches for 15 seconds and says when your hand is up. It opens no microphone. `talk-it-done-desktop hand picture.jpg` says what it sees in a picture.

## Without looking

| You hear | It means |
| --- | --- |
| Two notes up | She listens |
| A low note every few seconds | She is still working |
| One high note | Your yes was taken |
| Two notes down | Stopped |

A yes-or-no question ends with "Hold F9 for yes. Tap it for no." A screen reader can run beside it, and it says what the box you type into is for.

`"speak": false` in the settings turns the voice and the tones off.

## What is written down

`%APPDATA%\Talk It Done Desktop\diary.log` holds one line per event: the time, the kind of step, the number of the rule, the place on the screen she pointed at. For a picture it only says that there was one. It never holds what you said, typed or saw.

Codex keeps a log of its own, and some versions write every question into it, word for word, in the folder `.codex`. Up to version 0.4.0 of this app, what the AI was asked ended up there, too: your words and the names and texts of the window. Now Codex gets a folder of its own for that, which is deleted when Codex closes, or when the app starts the next time. If Codex doesn't accept that folder, it isn't used.
