<h1 align="center">Talk It Done Desktop</h1>
<p align="center"><b>Say it, and Line Rachel does it on your Windows PC. She says "done" only after she has looked.</b></p>
<p align="center"><img src="docs/pictures/hero.gif" width="760" alt="Somebody holds F9 and says: Write a thank-you note to Anna and save it. In a dark panel at the bottom of the screen is Line Rachel, a woman with curly hair, drawn with one white line. Her line runs out of the drawing, goes around the text field, and the note appears in it. Then it circles the button Save. A green tick grows out of the line, and she says: I saved thank-you.docx at 9:14 AM. I checked the file."></p>
<p align="center"><b>For everybody who would rather say it than click it, who wants to be shown where things are, or who wants an AI that asks first.</b></p>
<p align="center"><sub>Windows 11. Written in Rust. The two programs are about 11 MB together, without the speech files.</sub></p>

Hold **F9** and say what you want, or tap **F9** and type it. Her line runs across your screen to the button that comes next, *before* it is pressed. When the job is over, she tells you whether it was checked, and how.

Line Rachel is the one you talk to. She is drawn with one line, and that line is also her pointing finger and her answer. It makes waves while she listens, ties an amber knot when she needs you, and ends in a green tick when the result was checked. When it could not be checked, the line breaks, and she says so.

The code is under the [MIT licence](LICENSE). The drawings are not: see [LICENSE-DRAWINGS.md](LICENSE-DRAWINGS.md).

Want to talk to the Claude Code sessions on your PC from the kitchen instead? That is a project of its own: [Talk It Done](https://github.com/jimmyjames177414/talk-it-done). This app can take requests from it, when you [open the door for that](docs/details.md#from-an-echo).

[Why you'll want it](#why-youll-want-it) · [Try it](#try-it) · [Does it work?](#does-it-work) · [How it stays safe](#how-it-stays-safe) · [What she can't do yet](#what-she-cant-do-yet) · [Which AI](#which-ai) · [For whoever works on it](#for-whoever-works-on-it) · [All the details](docs/details.md)

## Why you'll want it

### "Done" comes with a receipt

> "I saved thank-you.docx at 9:14 AM. I checked the file."

An AI can say "done" about anything. Here it doesn't get to. Before the first step it has to name how the result will be checked, and no later check can take its place before the PC has seen that the first one is so. Then **plain code reads the check, not the AI**: the file, the switch, the text in the field. When a page says it in other words than expected, the AI may point to them once the PC has said "not yet". Only to words that are new since its last steps, and the receipt reads them to you, so you can judge for yourself. There are three honest answers: *done*, *not done*, or *I could not confirm it*.

The receipt is said and shown, and it isn't kept anywhere.

### Ask where, and she shows you

<img src="docs/pictures/show-me.gif" width="640" alt="Somebody asks: Where do I change the size of the text? The line runs to Screen in a settings window, and Line Rachel says: First press Screen. The person presses it with their own mouse. The line goes on to the next page and circles Text size. The person presses that too, and she says: That was the last step.">

"Where do I change this?" and her line runs to the button. **You** press it, then she shows the next one. So next time you know the way.

In this mode she can't press anything herself, whatever the AI answers. That isn't a setting: this part of the program is never handed a mouse or a keyboard, and code that tried to use one would not compile. When the words on a button say that it pays, deletes or sends, she warns you first.

### She asks before it matters

<img src="docs/pictures/asks-first.gif" width="640" alt="Somebody says: Delete the old drafts. An amber ring appears around the button Delete drafts, the line ties an amber knot, and Line Rachel asks: Shall I press Delete drafts in Drafts? It says delete. The person holds F9 while a bar fills. Only then the button is pressed. She says: Done at 9:14 AM. I checked the screen: it shows No drafts left.">

A price, a button without a name, words such as delete or send, a language she can't judge: she stops and asks, and a ring shows the button she means. **Yes: hold F9 until the bar is full. No: tap F9.**

A voice can never say yes. Not yours, not one from a video. A raised hand can't either. A key press that another program sends doesn't count either: it takes a finger on a key.

### "Undo that"

<img src="docs/pictures/undo.gif" width="640" alt="A letter ends with a sentence Line Rachel has just typed: I will bring a salad. Somebody says: Undo that. The line circles the letter, that sentence goes away, and the person's own words stay. Line Rachel says: I took back the text. I checked: it is as before.">

She takes back the last task: text she typed, files she moved, the volume, the sound and dark mode. It works in a text field in a browser, too (tested in Edge). She starts with the newest step and stops at the first one she can't take back, such as a press on a button. **If you changed something since, she leaves it alone and says so.** If you stop her halfway, say it again and she goes on.

### Esc means stop

<img src="docs/pictures/esc.gif" width="640" alt="Line Rachel is typing an invitation. In the middle of a word the person presses Esc. The panel says Stopped and goes away. The text stays as it was at that moment, and nothing more is typed.">

The stop is **a second small program of its own**, so it works even when the app hangs. If the app hangs while it is sending keys, it is closed within a fraction of a second, and no key stays held down. After Esc nothing more is sent; on a slow PC a few letters that were already on their way may still appear. `Ctrl+Alt+Shift+Esc` closes the app at any time.

**Take the mouse, and she lets go.** When you move it, click or press a key while she points, presses or types, she stops and says so. While she is still thinking, you can go on working: before each step she waits until your hands are still. [More about that](docs/details.md#when-you-take-over).

### She puts files where they belong

<img src="docs/pictures/move-a-file.gif" width="640" alt="Somebody says: Move the recipe to my documents. Line Rachel asks: Shall I move recipe.pdf from Downloads to Documents? One yes counts for all such moves in this task. The person holds F9, the file changes its folder, and she says: I moved recipe.pdf to Documents at 9:14 AM. I checked both places.">

One file at a time, only between your own folders, and never over a file that is there already. She asks before she does, and afterwards she looks in both places. [What she moves, and where](docs/details.md#files).

### She knows your other windows

<img src="docs/pictures/other-windows.gif" width="640" alt="A letter to Anna is open and ends with: My train gets in at. Behind it, mostly covered, is a window called My trip. Somebody says: Put in when my train arrives. It's in the other window. The panel says: Reading My trip. That window stays where it is. Then the line circles the letter, and 2:05 PM on Friday appears in it. Line Rachel says: Done at 9:14 AM. I checked Letter: it holds 2:05 PM on Friday.">

"Put in when my train arrives. It's in the other window." She can look at every open window, also behind others and on another screen, read one where it is, or bring it to the front. She presses and types only in the window you can see. [How that works](docs/details.md#other-windows).

### Raise a hand or call her, and she listens

With a camera you can talk without touching anything. Raise an open hand, wait two seconds for the two notes, say what you want, and lower it. **As long as your hand is up, she listens.** It does what holding F9 does, and F9 still works.

**Or call her: "Hey Rachel, open the calculator."** She listens until you stop talking. For that, choose **Listen for "Hey Rachel" (microphone)** in the menu of the icon by the clock. Then the microphone is on all the time. Its sound is listened to on your PC and forgotten. [What she does with it](docs/details.md#hey-rachel).

The raised hand is off until you switch it on, too: choose **Raise a hand to talk (camera)** in the same menu. Then the camera is on all the time, and so is its light. Each picture is looked at on your PC and forgotten. None is saved, and none is sent to anybody, not even to the AI. [What counts as a raised hand](docs/details.md#raise-a-hand).

### Claude Code can use your PC through her

A coding agent is blind outside its terminal. Switch it on with **Let Claude Code use this PC** in the menu of the icon by the clock, give Claude Code [one line](docs/details.md#from-claude-code), and it can look at your windows, press, type and open programs. "Open the app you just built, fill in the form and tell me what looks wrong."

**It gets no short cut.** The same rules are read before every step. The first time it wants to do something in a window, she asks you, and only your finger on F9 says yes. Banks and password managers stay hidden from it, Esc stops it, and so does taking the mouse.

It is off at first, because what stands in the windows it looks at goes to Claude. Other programs that speak MCP work, too.

### You can use her without looking

She says every answer, and a yes-or-no question ends with how to answer it. She speaks with a voice of her own, made on your PC, without internet. It is nobody's voice: it was made up from a description. On a PC that is too slow for it, the voice Windows has speaks instead. Soft tones tell the rest: two notes up, she listens; two notes down, she has stopped. The app is tested beside the NVDA screen reader on every change, with her own voice off, so that NVDA can be heard. [All the tones](docs/details.md#without-looking).

<sub>About the pictures: the app's window leaves itself out of every recording of the screen, so it can't be filmed. They are drawn by the app's own code instead, and its own thinking part does each task on a pretend PC. The windows and the AI's answers are made up, the AI answers sooner than a real one, and typing and pointing are slower, so that you can follow.</sub>

## Try it

You need Windows 11 and one AI to plan the steps.

1. Download `talk-it-done-desktop-setup.exe` from the [newest release](https://github.com/jimmyjames177414/talk-it-done-desktop/releases/latest) and start it. Press **Install**. It needs no admin rights.
2. It also fetches what she needs to hear and to speak: about 250 MB, and 395 MB on your disk. Without internet the rest is installed and you can type. Run the setup again to get speech later.
3. The app is in the Start menu as **Talk It Done Desktop**. When it runs, an icon sits by the clock.

Then hold **F9** and try one of these:

| Say | What happens |
| --- | --- |
| "What time is it?" | She answers. This one needs no AI |
| "Turn on dark mode", then "Undo that" | There and back, each with its receipt. No AI here either |
| "Where do I change the size of the text?" | With a settings window in front: her line shows you the way |
| "Circle the part with the prices" | Her line goes around it, and stays there for twelve seconds. She presses nothing |
| "Which windows are open?" | She tells you, without touching any of them |
| "What does this chart show?" | The AI gets a picture of that one window, once, and she tells you |
| "Write a thank-you note to Anna" | With an empty letter in front: she writes, then checks. She is told to stop there: Save is only for when you ask for it |

The setup isn't signed yet, so Windows may warn you: **More info**, then **Run anyway**. Where Smart App Control is on, Windows blocks it.

[Update it, remove it, check what is missing](docs/details.md#update-remove-check).

## Does it work?

Ten everyday tasks, with the real AI (Codex, on a ChatGPT plan) on one laptop, each of them twice. What she said about it counted for nothing. A separate program looked at what really came of it: in the window, at the server of the page, on the disk.

| Task | Worked | Seconds |
| --- | --- | --- |
| "Open the calculator" | 2 of 2 | 1 |
| "Write a short thank-you note to Anna in the letter" | 2 of 2 | 11 |
| "Undo that" | 2 of 2 | 1 |
| "Put Anna Berg into the name, tick Agree and save it" | 2 of 2 | 19 |
| "Put the blue mug into the basket" | 2 of 2 | 11 |
| "Search for teapot" | 2 of 2 | 3 |
| "Go to the practice window" | 2 of 2 | 41 |
| "How much is the small parcel?" | 2 of 2 | 2 |
| "Move practice-note.txt from my downloads to my documents" | 2 of 2 | 6 |
| "Turn on dark mode", then "Undo that" | 2 of 2 | 2 |

**She never said "done" when it wasn't so.** That was on 1 January 2027, and it didn't begin like that: the first run gave 7 of 10. In one of the next she put two mugs into the basket. Each fault was repaired, and all ten tasks ran again.

What this doesn't show: the windows and the shop were made up for it, the tasks were typed and not spoken, and the program answered her questions, two and a half seconds for each. So many questions in a few minutes were too much for Codex now and then. She waits then and asks again, which is where the 41 seconds come from.

## How it stays safe

```mermaid
flowchart LR
  you(("You")) -- "voice, stays on the PC" --> text["Speech to text"]
  text -- "your words, and a list of<br/>buttons and texts" --> ai["The AI plans<br/>steps and a check"]
  ai --> rules{"21 rules, before<br/>every step"}
  rules -- "not sure" --> ask["Hold F9 for yes"]
  rules -- "fine" --> hand["Her line points,<br/>then she presses"]
  ask -- "yes" --> hand
  hand --> look["Plain code<br/>reads the check"]
  look --> say["Done, not done, or<br/>I could not confirm it"]
```

- **Your voice stays on your PC.** Speech becomes text here. The AI gets that text and a list of the buttons and texts in the window in front. When a task is about another window, it also gets the titles of your open windows and the text of the one it needs, and the panel says which one is being read. When a name fits several programs or files, it also gets the names of those programs or the endings of those files. **It never gets sound.**
- **A picture only when it takes one.** When names and texts can't answer you, such as what a chart shows or which colour something has, the AI can ask for a picture. It gets one window, never the whole screen, and the panel says which one. Password fields, and texts that look like a key or a card number, are painted black first. It goes along with one question only, and [isn't kept](docs/details.md#pictures). `"pictures": false` in the settings turns this off.
- **The camera is off until you switch it on.** Then it only looks for a raised hand, on your PC. Pictures of you are never saved or sent. When the PC is locked, the camera is off. A raised hand opens the microphone and can't do anything else: it never says yes, and it never stops a task.
- **The microphone is open only while you want it to be:** while you hold F9 or your hand is up. Only when you switch on "Hey Rachel" is it open all the time, and then the icon by the clock says so. Two and a half seconds of sound are kept in memory, never on the disk. When the PC is locked, it is off. Calling her can't do more than a raised hand can: it never says yes, and it never stops a task.
- **She doesn't look at banks and password managers**, takes no picture of them, leaves them off the list of open windows, and she never types into password fields.
- **Pages can't give her orders.** After she has read a page, a mail or a document, or looked at a picture, she asks before she acts anywhere else, unless you named that program or site yourself.
- **Rules only add questions.** The rules are plain code and are read before every step the AI plans. A rule can add a question and never take one away.
- **No stop, no work.** If the stop program is gone, the app does nothing at all.
- **Tested where it counts.** More than 200 tests of the thinking part, and 23 on real windows, most of them with real keys, on GitHub's Windows machine. In one of them the AI lies about being done, and it is found out. In another, 2,000 made-up tasks run on a pretend PC that breaks at random, and "done" is only allowed when it is true.

## What she can't do yet

An app that doesn't claim what it hasn't checked needs a README like that, too.

- She only knows buttons and fields that Windows can name. In a program that draws everything itself, she can look at a picture and tell you what is there, but she can't press anything or circle it.
- What is private in a picture is painted over only where Windows tells her about it. A card number inside a photo is not, nor one that a page cuts into pieces. Some programs keep themselves out of pictures, and not every AI can look at one.
- A minimised window has to come to the front before she can read it or look at it, sometimes a browser that is covered all over too, and windows on another virtual desktop aren't on her list.
- "Undo that" knows only the last task, and only until the app closes. She can't take back presses, shortcuts, opened programs or a message that was sent. An old text that was written over comes back only in plain fields: in a page with formatting she can take out what she added at the end, and nothing else.
- She checks one thing for each task, and the receipt says which one. The AI is told to pick what comes true last, and it may add a better check on the way. If it only ever names the name field, "done" says that the name is there, and not that the form was saved. So read the receipt, too.
- No blind person has tried it yet. It was tested beside one screen reader, NVDA, on a test machine.
- It has not been tried with two screens. On one screen enlarged to 200 %, the places she would press and the ring around them were right.
- A raised hand has to be open and point up, within about two metres of the camera. In our test with photos of other people, 9 of 10 raised hands were found in a single look. A hand that rests on your cheek or your neck can look like one. Then she listens until it is gone, and **takes what she heard for a task**, also when you were talking to somebody in the room. The two notes and the panel tell you. Looking costs the PC a little all the time: on ours, about a quarter of one of its 20 cores.
- "Hey Rachel" was tried with made voices only: 160 of 168 were heard, with some noise around them, and five and a half hours of other people talking never woke her up. Your own voice may do better or worse. If somebody at home has that name, leave it off. She understands English and Chinese and speaks English. Other alphabets are read by the voice Windows has.
- The app doesn't update by itself. It can tell you when there is a newer version: **Tell me about new versions** in the menu of the icon by the clock. The setup isn't signed.
- She works in turns: she looks, asks the AI, and then does up to four steps. That takes some seconds each time. An AI that watches the screen all the time, as [Skydive](https://openai.com/index/meet-skydive/) does, would be quicker. That is the next big idea, and it isn't built.

## Which AI

At first she uses the [Codex](https://github.com/openai/codex) program you are signed in to. To change that, choose **Settings** from the icon by the clock:

| `kind` | What it uses | What you need |
| --- | --- | --- |
| `codex` | Codex, with your ChatGPT plan. It is locked down first; if Codex can't show that it only answers, it isn't used | Codex installed and signed in |
| `anthropic` | Claude | A key: `talk-it-done-desktop key anthropic` |
| `openai` | OpenAI, or any service that speaks its language | The model's `name`, maybe a `url`, and a key: `talk-it-done-desktop key openai` |
| `openai` with `"url": "http://127.0.0.1:11434/v1"` | A model on your own PC, such as Ollama | The model's `name`; no key |

If you wrote an `AGENTS.md` of your own for Codex, Codex reads it here, too. So a letter may come out signed with your name.

Keys are kept in Windows' Credential Manager, not in the settings file.

**Without any AI** she knows: open a program or a well-known site, volume, mute, dark and light mode, the time, and "undo that".

More about [files](docs/details.md#files), [Show me](docs/details.md#show-me), [Claude Code](docs/details.md#from-claude-code), [Hey Rachel](docs/details.md#hey-rachel), [using her without looking](docs/details.md#without-looking) and [what is written down](docs/details.md#what-is-written-down).

## For whoever works on it

| Where | What |
| --- | --- |
| `crates/core` | The thinking part. It can't reach the PC by itself, so its tests run on a pretend one |
| `crates/core/src/deeds.rs` | What the last task really did, for "undo that". In memory only |
| `crates/core/src/gate.rs` | The rules, R01 to R21. A number never gets a new meaning. A rule can add a question and never take one away |
| `crates/core/src/proof.rs` | The checks and the three answers |
| `src/files.rs` | Moving a file |
| `crates/core/src/echo.rs`, `src/win/door.rs` | Requests from an Echo: what one may look like, and the door they come through |
| `crates/core/src/guest.rs`, `src/mcp.rs`, `src/guest.rs` | The way in for Claude Code: its tools and its words, the small program it starts, and the app's side of it |
| `src/win/pipe.rs` | The doors themselves: who can open one, and who is behind it |
| `src/win` | Everything that calls Windows |
| `src/bin/talk-it-done-desktop-stop.rs` | The stop program |
| `scripts/setup.iss` | The setup file. `scripts/try-setup.ps1` tries it on GitHub's machine |
| `scripts/pictures` | Makes the pictures on this page again, without opening a window: `scripts/pictures/make.sh` |
| `crates/core/src/aloud.rs`, `src/win/voice.rs` | What she says, written for the ear, and her voice |
| `crates/core/src/grip.rs`, `src/win/grip.rs` | When you take the mouse or the keys, and who notices it |
| `crates/core/src/raise.rs`, `src/lookout.rs` | What a raised hand is, and who watches for it. `tests/hands` has drawn hands to try it on |
| `look` | Rachel's drawing as numbers, ten seconds of her voice, and the two small models that find a hand |

The first line of every source file of the app says what it may touch, such as `files` or `internet`. A test fails when a file reaches further than that.

```
cargo test -p line-core                      the thinking part, on any system
cargo test --features practice               the rest, on Windows
```

`tests/everyday.rs` is the program behind [the ten tasks](#does-it-work). GitHub runs them with a made-up AI on every change.

The tests on a real window press real keys, so they only run when `TALK_IT_DONE_REAL=1` is set. GitHub runs them on every change, and tries the app beside NVDA and the setup file from start to end.

What others made and this app uses: [docs/credits.md](docs/credits.md).
