<div align="center">

# Notch Code

**A notch for Windows that runs your AI agents, your music and your dev servers.**<br>
Native Rust. 1.5 MB. Made to be forked: point an agent at it and build your own.

[![CI](https://github.com/gabjesus15/Notch-Code/actions/workflows/ci.yml/badge.svg)](https://github.com/gabjesus15/Notch-Code/actions/workflows/ci.yml)
[![MIT](https://img.shields.io/badge/license-MIT-5dcaa5)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-85b7eb)
![Rust](https://img.shields.io/badge/Rust-native-ef9f27)

[Español](README.es.md) · [Make your own](docs/make-your-own.md) · [Guide for agents](AGENTS.md) · [Configuration](docs/configuration.md) · [Architecture](docs/architecture.md)

![The notch opening, handing a task to an agent, chatting with Claude and showing projects](docs/img/demo.gif)

</div>

A small black pill lives on the edge of your screen. Hover it and it opens: chats with Claude Code, tasks you hand to an agent,
your dev servers, music, a volume mixer and even a second PC. Move away and it's a pill again.

- **Agents without a terminal.** Several Claude accounts at once, permission buttons, images and videos, and what's left of your
  limits. When an agent finishes or needs you, the pill says so.
- **Light for real.** One 1.5 MB program. Closed, we measured 0.3 % of one processor core and 12 MB of its own memory. No
  Electron, no web view, no background service.
- **It knows when to disappear.** Full-screen game or video: it hides and stops asking for data. It never steals your keyboard.
- **Easy to make yours.** Four dependencies, one file per tab, and a window test suite an agent can run by itself without
  touching your PC.

## What's inside

| Tab | What you get | Shows up when |
|---|---|---|
| **Music** | Cover, progress, controls and volume of whatever is playing (Spotify, browser, any app) | always |
| **Sound** | Master volume, microphone, every app, and the output device | always |
| **Chat** | Chats with [Claude Code](https://claude.com/claude-code): several accounts at once, pictures and videos you can watch right there, permission buttons, model, effort and what is left of your limits | Claude Code is installed |
| **Tasks** | Notes you can hand to an agent, which works in the project you pick | always |
| **Projects** | Start, stop, open and read the log of dev servers here, or of services on a server over SSH | you list some |
| **Second PC** | Send files, share the clipboard, see and control its screen, all over SSH | you set one up |
| **This PC** | Processor, memory, NVIDIA graphics, disks, a timer, and settings | always |

Drag it to the top, left or right edge of any monitor and it remembers the place. The interface is in English or Spanish,
following Windows.

![A chat, the tasks and the projects open, and the closed pill](docs/img/notch.png)

## Start in two minutes

**Just use it:** download `notch.exe` from [Releases](../../releases/latest), put it in a folder of its own and open it. You need
Windows 10 or 11 (64-bit) and nothing else. It isn't signed, so Windows may warn you the first time.

**Build it yourself**, with [Rust](https://rustup.rs) 1.88 or later:

```powershell
git clone https://github.com/gabjesus15/Notch-Code.git
cd Notch-Code
cargo run --release
```

That's it: it works with no configuration. In **This PC** you can make it start with Windows, open its settings or quit.

For chats you also need [Claude Code](https://claude.com/claude-code) installed and signed in. They use your own Claude account
and its limits.

## Make your own notch

This repository is meant to be a starting point. The hard parts of a notch on Windows are done: a transparent always-on-top
window, spring animations, several monitors and scales, full-screen detection, focus that isn't stolen, and drawing text and
icons without a UI framework.

Fork it, open it with your agent and say what you want:

> Read AGENTS.md. I want my own notch from this project: keep music and tasks, remove the rest, make it green, and add a tab with
> the weather in my city. Run the checks and show me the pictures from tests/ui.py.

| You want to… | Start at |
|---|---|
| Hide tabs, add projects or accounts | `config.json`, [no code needed](docs/configuration.md) |
| Change colors, sizes and shape | `src/lienzo.rs` |
| Add or remove a tab | `src/panel/`, one file each |
| Change what the closed pill says | `src/app/pastilla.rs` |
| Connect a different AI agent | `src/chat.rs` |

[docs/make-your-own.md](docs/make-your-own.md) goes step by step, with more prompts to copy.

## Is it for you?

**Yes, if** you use Windows and want a notch, a dynamic island or a small always-there panel; if you run Claude Code and want its
chats at hand; or if you are looking for a real, readable example of a native Rust and Direct2D desktop app to build on.

**No, if** you need macOS or Linux (it uses Windows directly), a web-based UI you can restyle with CSS, or chats with an agent
other than Claude Code without writing code.

## Settings

**This PC → Settings** opens `%APPDATA%\Notch\config.json`. Changes apply when you save.

```json
{
  "projects_folder": "C:\\Users\\me\\Projects",
  "projects": [
    { "name": "My website", "folder": "C:\\Users\\me\\Projects\\website", "start": "npm run dev", "open": "http://localhost:3000" }
  ]
}
```

Every option is in [docs/configuration.md](docs/configuration.md), with a full example in [config.example.json](config.example.json).
To connect another PC, see [docs/remote.md](docs/remote.md).

## Privacy

- No telemetry and no accounts of its own. The notch itself makes no internet requests.
- It runs other programs that do, and only if you use them: Claude Code for chats, and Windows' `ssh` for your servers and
  second PC, with your own keys and `~/.ssh/config`.
- Chats, tasks and settings stay in `%APPDATA%\Notch`. It never sees or stores passwords.
- `start`, `stop`, `check` and `log` in `config.json` are commands that run with your permissions. Treat that file like a
  script: don't paste one from someone you don't trust.

## Contributing

Improvements are welcome, by hand or with an agent. [CONTRIBUTING.md](CONTRIBUTING.md) explains how, and [AGENTS.md](AGENTS.md)
has the map of the code, the rules, a glossary of the Spanish names, and how to test without touching anything on your PC.

## About the author's version

This project comes from a notch made to measure for one person and the machines in their house. **That version is special and
still exists separately**: it is wired into a job queue, overnight runs and automations that only make sense there, so it
isn't published and it isn't the same program.

This repository is the general version. The personal parts became settings or were left out, so not everything you may see in
a screenshot or video of the original is here, and the two evolve on their own.

## Thanks

Ideas, not code, came from other notches: PixelPerch, skylight, agentbro, vibe-notch, DynamicRust, boring.notch, Fuyu and
EchoIsland.

This is an independent project, not affiliated with Anthropic, Spotify, NVIDIA, MSI, EVGA or Redragon.

## License

[MIT](LICENSE): use it, change it and sell it if you like. Just keep the copyright notice.
