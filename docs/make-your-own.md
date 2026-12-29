# Make your own notch

You don't need to know Rust to start. You need Windows 10 or 11, [Rust](https://rustup.rs) to build it, and, if you want help, an
AI coding agent.

## 1. Get your copy

Fork the repository on GitHub, clone your fork and run it:

```powershell
cargo run --release
```

If another notch from this project is already open, quit it first (**This PC → Quit**): only one runs at a time.

## 2. Try settings first

Hiding tabs, adding projects, accounts or a second PC needs no code. Look at [configuration.md](configuration.md) before changing
anything.

## 3. Ask your agent

Claude Code reads `CLAUDE.md`, and most other agents read `AGENTS.md`; here they say the same. Messages that work well say what you
want to see and end by asking for proof. Some to copy:

**Your look**

> Read AGENTS.md. Change the notch to my style: dark blue background, orange accent and rounder corners. The colors are at the top of
> src/lienzo.rs; look for any others written directly in the code. Run the checks and show me the pictures from tests/ui.py.

**A new tab**

> Read AGENTS.md. Add a tab called "Pomodoro" with 25 and 5 minute rounds and how many I've done today. While it runs, show the time
> left in the closed pill. Follow "Common changes", add its test to tests/ui.py and show me the pictures.

**Less is more**

> Read AGENTS.md. I only want music and volume. Remove the other tabs and the code, settings, texts and docs that nothing uses
> anymore. The checks have to pass.

**A different agent in the chat**

> Read AGENTS.md and src/chat.rs. I want chats to use <my agent's command-line program> instead of Claude Code. First tell me which
> parts of the protocol it can't cover, such as permissions, limits or images. Don't change anything until I answer.

## 4. Make it a separate program

If you want yours to run next to this one, or you plan to share it, change what identifies it:

- The window class and the mutex (`NotchClase` and `Local\Notch`) in `src/app/mod.rs`.
- The settings folder (`%APPDATA%\Notch`) in `src/config.rs`.
- The "start with Windows" entry in `src/acciones.rs`.
- The name in `Cargo.toml`, and the README.

Keep the copyright notice in `LICENSE`, and add your own line if you like. A link back is appreciated, not required.

## 5. Things a notch has to get right

They are already solved here, and they are easy to break. If you change these parts, check them again:

- With a game or video full screen, it hides, and nothing keeps working underneath.
- Hovering never takes the keyboard. Only a click does, and closing gives it back.
- When nothing moves, it uses almost no processor. Look at Task Manager for a minute with the pill closed.
- It looks sharp at 100, 125, 150 and 200 % scale, on every edge, and after you unplug a monitor.
