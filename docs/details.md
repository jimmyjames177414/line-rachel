# The details

Back to the [README](../README.md).

## Update, remove, check

To update, run a newer setup. It asks the running app to quit first, and it fetches only the parts of her hearing and her voice that are new.

**Tell me about new versions** in the menu of the icon by the clock makes her ask GitHub which version is the newest, when she starts and then once a day. GitHub sees the address of your internet connection and the name of the app, as when you open its page, and nothing else. When there is one, she says so, and the menu begins with **Get version ...**, which opens the page. She never fetches or installs anything by herself.

Only version 0.3.0 has to go by hand: it was called Line Rachel, and you remove it under **Settings > Apps**.

To remove it, use **Settings > Apps** in Windows. Your settings in `%APPDATA%\Talk It Done Desktop` and your keys stay. `talk-it-done-desktop key anthropic` with an empty line removes a key.

`talk-it-done-desktop check` in a terminal says what is ready and what is missing.

## When you take over

- **While she points, presses or types** your own hands mean stop: a click, the wheel, a key, or the mouse moved by about a finger's width on the screen. A bump against the desk doesn't count, nor do the volume and music keys and F13 to F24. What you typed in that moment goes where the cursor is, so it can stand in the middle of her text. What was done until then stays, and "undo that" takes it back where it can.
- **Before each step** she waits until your hands have been still for most of a second, and then looks at the window again. So you can read, scroll and write while the AI thinks. After a minute of waiting she gives up.
- **Somebody else's hands count as yours:** the mouse and the keys of a remote control, such as TeamViewer, or of the keyboard on the screen. So does a program of your own that presses keys, such as one for macros.
- **It doesn't look all the time,** only while a task is at work. Which key it was isn't kept, only when it was.
- A finger on a touch screen doesn't count yet. Use Esc for that.

`"let_go": false` in the settings turns it off. Then only Esc and the talk key stop her.

## Files

She can move one file at a time into another folder, under the same name. Only between your own Desktop, Documents, Downloads, Pictures, Music and Videos, only on the same disk, and never over a file that is there.

She asks before she does. One yes counts for every move in that task, until she asks you something else. Moving a file into OneDrive or out of it has a question of its own, because people you share it with may notice.

## Typing

After typing, the AI is told to stop there. Save, Send and the like are only for when you ask for exactly that.

## One yes for the whole window

When she can't read what a button says, she asks once. That yes counts for all such buttons in the same window and on the same site, until the task ends. For Claude Code the task ends when it has wanted nothing for two minutes. A price, a word such as delete, a shortcut she doesn't know, and every button in mail, chats and shops, or beside a box to write a message in, ask each time. So does a nameless button when a browser doesn't tell which page it shows. Going to another tab of the browser needs no question, but what she does there can.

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

- **What counts:** an open hand, the palm or the back of it, with the fingers up, for two seconds. Two notes up tell you that she listens, so speak after them.
- **When it ends:** the hand is down, or a fist, for most of a second. While you talk it may lean and move. What was heard is then done, as if you had let go of F9. That also holds when you raised your hand without meaning it, so switch this off when you talk with somebody in the room.
- **What doesn't count:** a hand that holds a phone or a cup, points, or shows a thumb. A hand that was there when the camera started has to go away first. After a minute she stops listening and does nothing with what she heard. If a poster with a raised hand hangs in view, turn the camera: every time somebody walks past it, it counts as a new one.
- **While she works on something it does nothing.** It doesn't stop her, and when she asks for a yes, only the key counts. To stop her, press Esc or hold F9.
- **In a call it does nothing.** As long as another program on this PC is using the microphone, she leaves your hand alone and the panel says so once. If a call begins while your hand is up, she does nothing with what she heard. F9 works.
- **A program that always listens** and is no call, such as one that waits for its own wake word, would keep your hand from ever working. Write its name into the settings, `"no_call": ["python"]`, and start the app again. Then it doesn't count. `talk-it-done-desktop check` says if a program is in the way right now.
- **Other programs can use the same camera** at the same time. She never takes it for herself.
- **Which camera:** one that is plugged in goes before the one in the PC, and both before one that a program makes up, such as for streaming. For another one, put a part of its name in the settings, `"camera": "Logitech"`, and start the app again.
- **If the camera goes away** while your hand is up, she stops listening and does nothing with what she heard. She looks for a camera again every few seconds.
- **Your pictures:** they stay in memory until the next one comes. Nothing about them is written down, not even that a hand was up.

`talk-it-done-desktop hand` in a terminal watches for 15 seconds and says when your hand is up. It opens no microphone. `talk-it-done-desktop hand picture.jpg` says what it sees in a picture.

## Hey Rachel

Switch it on with **Listen for "Hey Rachel" (microphone)** in the menu of the icon by the clock. Then say "Hey Rachel" and what you want, in one go or with a pause of up to six seconds. Two notes say that she listens. When you have said nothing new for a second and a half, she does it. F9 takes over at any moment.

- **Two listeners:** a small model knows only these two words and listens all the time. It needs about a fiftieth of one core. When it believes that it heard them, the part that turns speech into text looks at the last two and a half seconds, and without her name in there nothing happens.
- **The sound stays in memory,** two and a half seconds of it while she waits for her name, and goes nowhere. While you type to her, nothing is kept. Only the text of what you said after her name goes to the AI, as with F9.
- **While another program uses the microphone** she doesn't listen: you may be in a call. A program that always records goes into `"no_call"`, as with a raised hand.
- **When the sound breaks off** in the middle, such as when a headset is pulled out, she does nothing with what she heard.
- **She doesn't hear herself.** While she talks she doesn't listen for her name.
- It never says yes to a question, never stops a task, and does nothing while one is at work. When the PC is locked, the microphone is off.
- After half a minute without a pause she gives up and does nothing. A television may be on.

`talk-it-done-desktop name file.wav` says where her name is in a recording (16 kHz, 16 bit, one channel), and what comes after it.

## From an Echo

Say it in the kitchen, and it happens at your PC. For that you need [Talk It Done](https://github.com/jimmyjames177414/talk-it-done), which listens to your Echo, on the same PC. This app only opens a door for it, and the door is shut until you choose **Take requests from an Echo (Talk It Done)** in the menu of the icon by the clock, or put `"from_echo": true` in the settings and start the app again.

- **It counts as spoken words, no more.** The same rules are read before every step. Whatever needs a yes waits for a finger on the key at the PC, for a minute, and the panel says "From the Echo". The first press only says that you are there, because you may have wanted to talk. Then she asks you, and you hold the key for yes. There is no way to send a yes through this door.
- **The PC goes first.** While she works on something, or the key is held, a hand is up or the box to type into is open, a request gets "busy". When you talk with the key or type a task, that stops what came from the Echo. So does shutting the door. But it uses the window in front, like every task. If you are writing a letter there, she waits until your hands are still, and then that letter is what she works in.
- **When the PC is locked** a request gets "locked", and a task from the Echo that still runs is stopped.
- **"Undo that"** takes back the last task, wherever it came from. A question is answered where it was asked.
- **You hear the answer at the Echo.** At the PC the panel shows it. Only a question that needs a yes is said here, too. The answer can hold what stands in your windows, so everybody near the Echo may hear it.
- **Nothing is on the network.** The door is a named pipe that only your own Windows user can open, from this PC. Other programs that run as you could use it, too, while it is on. They get no further than a voice does.

For whoever builds the other side: `talk-it-done-desktop from-echo` reads one line of JSON and prints one line of JSON at a time.

```
in    {"v":1,"id":"8 to 64 letters, digits, - or _","at":1800000000000,"do":"task","text":"Turn on dark mode"}
out   {"id":"...","state":"heard","text":""}
      {"id":"...","state":"asks","text":"Shall I press Delete in Drafts? It says delete."}
      {"id":"...","state":"done","text":"..."}
```

`at` is the time in milliseconds since 1970. A request that is older than ten seconds, or that came before, isn't taken. `do` is `task`, `stop` or `state`. `stop` does what Esc does, but only for a task that came through this door. `heard` and `asks` are on the way. The last line is one of these:

| State | It means |
| --- | --- |
| `done` | Done, and a check has read it |
| `answered` | She said something. There was nothing to check |
| `question` | She needs to know more. The next task within two minutes is the answer |
| `unsure` | It could not be confirmed |
| `failed` | It didn't work, or the request wasn't taken |
| `no` | You said no, or nobody came to the PC |
| `stopped`, `busy`, `locked`, `off`, `ready` | What they say. `off` also when the app isn't running |

Go by the last line. The exit code only tells whether the line you sent was a good one: 0, or 2 when it couldn't be read, was too old or had come before, or when the app didn't answer.

## From Claude Code

Claude Code can look at your windows and work in them, through this app and by its rules. So can other programs that speak MCP, the language such programs have for their tools.

1. Click the icon by the clock and choose **Let Claude Code use this PC**, or put `"claude_code": true` in the settings and start the app again.
2. Tell Claude Code once where the app is, in PowerShell:

```
claude mcp add --scope user talk-it-done "$env:LOCALAPPDATA\Programs\Talk It Done Desktop\talk-it-done-desktop.exe" mcp
```

When Claude Code runs inside WSL, the path begins with `/mnt/c/Users/`, your Windows name and `/AppData/Local/`. Start Claude Code again after that.

It gets five tools:

| Tool | What it does |
| --- | --- |
| `look` | The window in front: a numbered list of its buttons, fields and texts |
| `windows` | The list of open windows |
| `read_window` | The text of one of them, where it is |
| `picture` | A picture of one of them, with what is private [painted black](#pictures) |
| `act` | Up to four steps: press, type, a shortcut, scroll, open a program or a page, bring a window to the front, move a file |

- **Looking isn't asked, acting is.** Before its first step in a window, or on a site, she asks you. That yes counts there until you say no, stop it, switch it off or lock the PC, or until ten minutes pass without it. Opening a program or a page and moving a file are asked every time, and so is everything a rule asks about anyway, such as Delete, Send or a terminal. Bringing a window to the front changes nothing in it, so that isn't asked.
- **A yes is a finger on the key,** as always. The first press says that you are there, and then she asks you, and you hold the key. Claude Code can't send a yes, and it can't press the key for you.
- **It has to say what it is for,** and the panel shows that, with "Claude Code does this. Esc stops it". These are its own words, and nobody checks them. Look at the button in the ring when she asks.
- **You go first.** The talk key ends what it does, and so do Esc, the mouse and the keys, as [when you take over](#when-you-take-over). Then it is told which steps were done, and to ask you before it goes on. After a no or a stop it has to wait ten seconds. While it only thinks, it is in nobody's way: Esc belongs to the window you work in, and a raised hand or a request from an Echo goes first.
- **When the PC is locked** it gets nothing, and what still runs is stopped.
- **What stands in your windows goes to Claude.** Everything `look`, `read_window` and `picture` bring is sent to the service behind Claude Code, as with the code it reads. Banks, payment pages, password managers and password fields are left out, and a check tells it no more than it gets to see, so it can't find them out by guessing. Your mail isn't, when it is open. That is why it is off at first.
- **Nothing is on the network.** Claude Code starts a small helper, and that one goes through a named pipe that only your own Windows user can open, from this PC. Other programs that run as you could use it, too, while it is on. They see what Claude Code sees, and the same rules hold for them.

"Undo that" takes back what it did last, where that is possible.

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
