# LLP 1282: Terminal apps on another computer

**Type:** Research
**Status:** Complete
**Systems:** `host/terminal/`, `host/tui-stub/`, `apps/harness/`, `apps/llp/`
**Related:** LLP 1211, LLP 1211.001, LLP 1211.002, LLP 1210
**Source:** Exact at `b144c13ada`; [RFC 4254 §5.2](https://www.rfc-editor.org/rfc/rfc4254#section-5.2); [OpenSSH `channels.h` and `ssh.c`](https://github.com/openssh/openssh-portable); [OpenSSH 10.6 release notes](https://www.openssh.org/txt/release-10.6); [the Mosh paper](https://mosh.org/mosh-paper.pdf)

## Question

People run coding agents and other terminal apps on a remote computer and use them through `ssh`. Every keystroke makes a round trip, and every change of the screen crosses the connection as escape sequences. Should Exact do better, and at which layer?

## What crosses the connection today

The full-screen writer sends the cells that changed. Measured at 120 by 40 cells, on the writer's own output:

| Update | Bytes |
|---|---|
| A typed character, `apps/harness` | 72 to 76 |
| A line of scrolling, `apps/llp` | 6,475 |
| A page of scrolling, `apps/llp` | 7,147 |
| 200 batches of streamed text, 4,477 characters in all, `apps/harness` inline | 167,867 |

Single updates are medians. The harness has no live agent, so its real screen was given a test session that streams four words at a time from a list of twenty.

Two habits of the writer caused most of the bytes:

- **Scrolling rewrites the pane.** The writer compares each cell with the one that was in the same place. After a scroll, nearly every cell differs.
- **An inline region that grows is erased and redrawn.** This happened in 33 of the 200 batches, once for each new line, and made up 68% of the bytes. The cost rises with the length of the answer. [1282.000 D2](1282.000-terminal-output-and-typed-keys.rfc.md#d2-keep-the-rows-of-an-inline-region-that-grows) ends this.

`ssh -C` removes about a third. OpenSSH 10.6 stopped matching repeated text and only shortens common bytes, so a row that is sent again costs nearly as much as the first time. With 10.6 on both ends, the scrolling frames shrank by 36% and the streamed text by 37%.

## The frame on screen can be seconds old

The host treats a frame as shown once the operating system accepts its bytes. Over `ssh`, the receiver grants the sender a window, which OpenSSH sets to 1 MiB for a terminal session, and the bytes wait there and in the sockets.

A test program drew 60 frames per second of 7,448 bytes on another computer, and the near end read at a fixed rate:

| Near end reads | Age of the frame on screen | With a 16 KiB limit on unanswered bytes |
|---|---|---|
| 100 KB/s | 11 s after 15 s, then steady | 0.13 s median, 0.21 s at most |
| 300 KB/s | 3.7 s after 15 s, then steady | 0.08 s median, 0.17 s at most |

The limited runs lasted 10 s. They asked the terminal for a status report after each frame and skipped frames while more than 16 KiB was unanswered. At 100 KB/s both runs showed 13.4 frames per second.

An app that redraws only small changes does not fill the window. The load above needs a scroll, a growing answer or a surface that repaints often.

## Typing can approve a command

This needs no network. While `apps/harness` asks whether an agent may run a command, it disables the prompt. Without the guard in [1282.000 D1](1282.000-terminal-output-and-typed-keys.rfc.md#d1-typing-never-presses-a-control-that-replaced-the-field), the host then moves focus to the first control, which is "1. Yes", and Enter or Space presses it.

In the real program on a local terminal, without the guard, a person sends a prompt and goes on typing:

| Typed 80 ms after Enter | Result |
|---|---|
| `and then` | the space approved the command |
| a second Enter | approved |
| `andthen` | not approved |

LLP 1211 §1 drops a key typed before the question is written, and that works. These keys came after it was written and before anybody could have read it.

Distance makes it worse. With the output shown one second late, a `1` typed half a second after Enter approved a command that was not yet on the screen.

The harness answers from fixed text and runs no commands. An app that copies its screen for a real agent would inherit the fault.

## What a split would save

The other approach runs the view on the near computer and the app's data code on the far one. `CallHandler` is where it would be cut: arguments and replies are already bytes, and an asynchronous form serves the worker thread.

For the same 200 batches:

| What is sent | Bytes | With `ssh -C` |
|---|---|---|
| The screen, inline | 167,867 | 106,536 |
| Whole replies, answer only | 495,276 | 263,648 |
| Whole replies, with 40 earlier entries | 6,634,676 | |
| Only the changes | 9,167 | |

- **It saves waiting.** Typing 13 characters into the harness's prompt made no call to app code. Scrolling in `apps/llp` moves an offset that the host holds. Both would be immediate at any distance.
- **It saves bytes only if it sends changes.** Whole replies cost more than the screen and grow with the session.
- **It does nothing for an app that handles each key in its own code,** such as `apps/vim`.
- **A lost connection can repeat an action.** The harness sends each action as an argument of the call that reads its session, and the far process remembers in memory which ones it has done. A new process would do the last one again. Actions would need calls of their own that are never sent twice.

## Options

| | Person installs | Fixes stale frames | Fixes typing delay | Work |
|---|---|---|---|---|
| **A. Leave it.** Suggest Mosh | Mosh on both ends | yes | for simple echo | none |
| **B. Send less, and guard typed keys** ([1282.000](1282.000-terminal-output-and-typed-keys.rfc.md)) | nothing | partly | no | small, in `host/terminal` |
| **C. Wait for the terminal** before drawing more | nothing | yes, without a remote multiplexer | no | medium |
| **D. Split at the calls** | the app on both ends | yes | yes, except per-key apps | large, and a protocol to keep |
| **E. Server-driven screens in the terminal** (LLP 1210) | a general client | yes | only for state the client holds | large: a second way to author terminal apps |

Mosh paces frames to half the round trip and shows a guess at the echo of a key. It needs a UDP port and does not make scrolling local.

## Who needs it

No issue in the tracker asks for this. Four apps in the tree have a terminal screen (`apps/harness`, `apps/llp`, `apps/notes` and `apps/vim`), and `host/tui-stub/examples` has two more. None is known to be used over `ssh`.

## Finding

Do B. The guard on typed keys fixes a fault that every terminal app can have, near or far. Sending less when an answer grows is a small change that also saves work locally.

Leave C, D and E until a person uses an Exact app over `ssh` and says what is slow. D also needs an app to be built against.

## Not measured

Windows consoles, terminal multiplexers, connections that lose packets, and real agent output.
