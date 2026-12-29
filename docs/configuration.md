# Configuration

Everything is optional. Settings live in `%APPDATA%\Notch\config.json`, which **This PC → Settings** creates and opens. The
notch reads it again when you save. If it has a mistake, the notch keeps the previous settings and tells you the line.

A full example is in [config.example.json](../config.example.json). It is JSON, so write Windows paths with double
backslashes: `C:\\Users\\me`.

| Key | Default | What it does |
|---|---|---|
| `language` | `"auto"` | `"en"`, `"es"`, or `"auto"` to follow Windows |
| `hidden_tabs` | `[]` | Tabs you don't want: `music`, `sound`, `chat`, `tasks`, `projects`, `remote` |
| `projects_folder` | your user folder | Where your main Claude account works. Its subfolders are offered when you assign a task |
| `claude` | found by itself | Full path of Claude Code, if it isn't in `~\.local\bin` or in `PATH` |
| `accounts` | `[]` | More Claude accounts |
| `projects` | `[]` | What appears in **Projects** |
| `remote` | none | Your second PC. See [remote.md](remote.md) |
| `lights` | `[]` | See [lights.md](lights.md). Only for three specific devices |

## `accounts`

You rarely write this by hand: the accounts button in **Chat** adds, signs in and removes them.

```json
{ "name": "Work", "folder": "C:\\Users\\me\\Projects\\acme", "profile": "C:\\Users\\me\\.claude-work" }
```

- `folder`: where that account works.
- `profile`: its own Claude Code folder (`CLAUDE_CONFIG_DIR`), with its own sign-in. Leave it out to use the main account's
  sign-in in another folder.

Removing an account from the list keeps its profile and chats on disk.

A new profile starts empty: your skills, hooks and settings from the main account aren't copied. Copy what you want from
`~\.claude` to the new profile's folder.

## `projects`

| Key | What it does |
|---|---|
| `name` | What you see. Required, and different for each one |
| `folder` | Where the commands run, on this PC |
| `start` | Command that starts it |
| `stop` | Command that stops it. On this PC it isn't needed if the notch started it: it closes the program and its children |
| `check` | Command that succeeds (exit code 0) when it is running |
| `open` | Address or file for the **Open** button |
| `log` | On this PC, the path of the log. Over SSH, the command that prints it |
| `ssh` | Run on another machine: an alias from your `~/.ssh/config` |
| `service` | With `ssh`, a systemd service. Start, stop, state and log work with just this |

On this PC, commands run in CMD and what they print goes to `%APPDATA%\Notch\logs`. Without `check`, a project counts as running
if the notch started it and it is still open, or if something answers at a `localhost` address in `open`.

```json
[
  { "name": "Website", "folder": "C:\\code\\website", "start": "npm run dev", "open": "http://localhost:3000" },
  { "name": "API", "ssh": "my-server", "service": "api" },
  { "name": "Bot", "ssh": "my-server", "start": "docker start bot", "stop": "docker stop bot",
    "check": "docker ps -q -f name=bot | grep -q .", "log": "docker logs --tail 300 bot" }
]
```

SSH has to work without asking anything: use a key, connect once by hand to accept the server, and for `service` a user
allowed to run `systemctl start` and `stop`.

## Other files in `%APPDATA%\Notch`

| File | What it has |
|---|---|
| `state.json` | What the notch remembers: monitor, edge, last tab, colors |
| `tasks.json` | Your tasks |
| `chats\` | Your conversations and what you pasted into them |
| `logs\` | Output of your projects |
| `notch.log` | What the notch did and what failed |

To start over, quit the notch and delete the folder. To uninstall it, turn off **Start with Windows** first, then delete the
folder and `notch.exe`.
