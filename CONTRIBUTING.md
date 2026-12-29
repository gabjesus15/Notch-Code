# Contributing

Bug reports, fixes and new ideas are welcome, in English or Spanish. *Puedes escribir en español.*

## Reporting a problem

Say your Windows version, what you did, what happened and what you expected. `%APPDATA%\Notch\notch.log` often has the cause.
Read it before sharing: it can include paths and project names of yours. Don't attach `config.json` or the `chats` folder.

If the problem is a security one, use *Security → Report a vulnerability* on GitHub instead of a public issue.

## Making a change

1. For something big, open an issue first so we agree on it before you spend time.
2. Read [AGENTS.md](AGENTS.md). It has the map of the code, the rules and the checks, for people and agents alike.
3. Keep each pull request to one thing.
4. Run the checks:

   ```powershell
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   cargo build --release
   python tests/ui.py target/release/notch.exe
   ```

5. If it changes how something looks, add a before and after picture.

## Using an AI agent

Go ahead. Claude Code reads `CLAUDE.md`, and most other agents read `AGENTS.md`, so they start with the same instructions. A
good first message is what you want and why, for example:

> Add a "copy path" button to each project in the Projects tab. Follow AGENTS.md, run its checks and show me the pictures.

You are responsible for what you send: read the change, try it, and say in the pull request that you used an agent and what you
tested yourself.

## What fits here

This is the general version of a personal project, so it should be useful to someone who has just installed it. Things that
only work with one person's machines belong in a fork, or behind a setting. Changes that make it heavier, add background work
or interrupt people while they play or watch something will probably be declined.

By contributing you agree that your work is published under the [MIT license](LICENSE).
