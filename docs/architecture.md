# Architecture

One process, one window, and a few threads that sleep most of the time. Names are in Spanish; see the glossary in
[AGENTS.md](../AGENTS.md#glossary).

```
 worker threads                        window thread (src/app)
 ──────────────                        ───────────────────────
 medios      what's playing     ──┐
 sonido      mixer                │    static Mutex     App::vivo / datos_nuevos
 pc          measurements         ├──► + avisar()  ───► copy what changed
 chat        Claude processes     │    (PostMessage)    decide if anything visible changed
 proyectos   projects, config     │                     draw one frame, or sleep
 remoto      second PC          ──┘
                                       click ──► Accion ──► instant: App::clic
                                                        └──► slow: acciones::hacer, in its own thread
```

**The window.** `src/app` owns a borderless, always-on-top layered window. Each frame is drawn on the processor with Direct2D
into a bitmap that is handed to Windows with its transparency, so it doesn't wake the graphics card. `Resorte` (spring) animates
the size. When nothing moves the thread is blocked in `WaitMessage`.

**Drawing and clicking are the same step.** A tab is a function that draws top to bottom and returns its height. As it draws it
registers clickable zones, each with its `Accion`. It runs once without painting to measure, then to paint. There is no widget
tree.

**Not getting in the way.** Every 300 ms, and when the foreground window changes, `pantalla_completa` looks for a window covering
a whole monitor. On the notch's monitor, it hides. On another, it stays still. In both cases `OCUPADO` tells the other threads
to stop asking for data.

**Chats.** Each chat is a `claude` process speaking JSON lines (`stream-json`) over its input and output. Settings such as the
model, and questions such as what is left of your limits, use control requests, which don't spend tokens. Permission requests
become buttons. To show a file, Claude writes `SHOW_IMAGE: <path>`; only paths on local disks are accepted, and programs are
never run, just shown in their folder. Pictures and videos open inside the notch (`visor.rs`): one thread per item loads it, or
plays it with Windows' `MediaPlayer` and copies each frame to memory. Everything is released when it closes. An account is a
different `CLAUDE_CONFIG_DIR`.

**Projects.** On this PC, commands run in a hidden CMD and the notch keeps the process so it can close it with its children. On
other machines it uses Windows' `ssh` with `BatchMode`, so it never waits for a password. All are checked at once every 30
seconds.

**The second PC.** A program started over SSH can't see the desktop, so there are two pieces of `notch-remote.exe`: `puente`
(bridge), started by SSH, and `pantalla` or `portapapeles`, started in the user's session through a scheduled task. They talk
through a named pipe that only that user can open. Messages are a letter, a length and the content (`src/cable.rs`). The screen
is sent as JPEG, one image at a time and only when asked, so a slow network lowers the frame rate instead of adding delay.

**Settings.** `config.json` belongs to the person: English keys, checked strictly, and reread when it changes. The notch only
writes to it to add or remove accounts, leaving the rest as it was. `state.json` belongs to the notch.

**Languages.** The Spanish text in the code is the key. `t()` looks it up in the table for the current language, and a unit test
compares the tables with the source.

**Tests.** With `NOTCH_DIR` set, everything lives in that folder and side effects are only logged. `tests/ui.py` sends window
messages (`WM_PRUEBA`, in `src/app/ventana.rs`) to ask which zones exist and to simulate the mouse and keyboard.
