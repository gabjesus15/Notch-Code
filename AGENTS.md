# Guide for AI agents

Read this before changing code. People will find it useful too.

## What this is

A Windows-only desktop program in Rust: a pill on the edge of the screen that opens into a panel. It draws everything itself
with Direct2D on a layered window. There is no web view, no UI framework and no async runtime. `docs/architecture.md` explains
how the pieces talk to each other.

**Names, comments and commit history in the code are in Spanish; docs are in English.** Keep it that way: new code uses the
same words as the code around it. There is a glossary below.

If the person wants their own notch rather than a contribution to this one, read `docs/make-your-own.md` too: what they ask for
wins over the product choices here, but the technical care below still applies.

## Rules that matter most

1. **Don't get in the way.** With something full screen the notch hides and stops working (`util::ESCONDIDO`,
   `util::OCUPADO`). Any new thread, timer or poll has to respect them. Never take keyboard focus except after a click.
2. **Nothing runs when nothing moves.** The window only redraws when something changed. Don't add permanent timers, busy
   loops or animations that run while the pill is closed.
3. **It has to work with nothing configured.** No Claude, no second PC, no projects, no RGB hardware. Hide what doesn't apply;
   never show an error for something the person didn't set up.
4. **Never block the window thread.** Anything that touches disk for long, SSH or another program goes in another thread and
   calls `avisar()` or `avisar_vivo()` when done.
5. **Every visible text goes through `t("...")` or `tf!("... {}", x)`**, written in Spanish, with its translation in
   `src/idioma/en.rs`. A test fails if one is missing or left over. Never compare against translated text to make a decision.
6. **Nothing personal in the code**: no paths, machine names, accounts or keys. If someone needs a different value, it is a
   setting in `src/config.rs` and `docs/configuration.md`.
7. **Lights write to real hardware.** Don't change or add packets in `src/luces.rs` without reading `docs/lights.md`. A wrong
   one can freeze a mouse or damage a keyboard. Never send one to try it out; ask the person first.
8. Few dependencies: today `serde`, `serde_json`, `windows` and `windows-numerics`. Ask before adding another.

## Check your work

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
python tests/ui.py target/release/notch.exe
```

`tests/ui.py` opens the real window and uses it like a person would (Python 3.10+, about a minute). It uses a temporary folder,
a fake Claude and a simulated mouse, so it doesn't touch the person's settings, spend their Claude limits or move their mouse.
It doesn't start if something is full screen.

- `python tests/demo.py target/release/notch.exe docs/img/demo.gif` records the README animation again.
- Only some: `python tests/ui.py target/release/notch.exe chat tasks`
- With pictures, to look at what you changed: `--shots shots` (needs Pillow). **Look at them** after any visual change.
- Close your own test instance, never someone's running `notch.exe`.

If you add a feature, add its case there. Setting `NOTCH_DIR` is what turns on test mode: opening things, sound, lights and
SSH are only written to `notch.log`. Guard new side effects with `config::PRUEBA` in the same way.

## Where things are

| File | What it has |
|---|---|
| `src/main.rs` | The list of modules and `main` |
| `src/app/mod.rs` | The window's state, when it redraws, opening and closing, announcements, start-up |
| `src/app/pastilla.rs` | What the closed pill says and how it is drawn |
| `src/app/raton.rs`, `teclado.rs` | Clicks (`clic` is the big `match` of actions), wheel, bars; focus and keys |
| `src/app/lugar.rs` | Monitor, edge, dragging, full-screen detection |
| `src/app/ventana.rs` | Windows messages, and the commands the tests use |
| `src/acciones.rs` | `Accion`: everything a click can ask for. `hacer` runs the slow ones in another thread |
| `src/panel/mod.rs` | The tabs (`Tab`), which ones show, and shared pieces (`campo`, `interruptor`, `raya`) |
| `src/panel/tab_*.rs` | One file per tab: a function that draws it and returns its height |
| `src/lienzo.rs` | Drawing: boxes, text, icons, bars, buttons, images, and the clickable zones |
| `src/config.rs` | `config.json` (what people choose) and `state.json` (what the notch remembers) |
| `src/idioma/` | Translations |
| `src/chat.rs`, `cuentas.rs`, `adjuntos.rs` | Claude Code processes, accounts, attachments |
| `src/visor.rs` | The big view of a chat's pictures and videos: loading, playing, zoom and its controls |
| `src/medios.rs`, `sonido.rs` | What's playing; mixer and outputs |
| `src/pendientes.rs`, `proyectos.rs`, `pc.rs` | Tasks; projects; measurements |
| `src/luces.rs` | Fixed colors for three specific devices |
| `src/remoto.rs`, `src/bin/notch-remote.rs` | The two ends of the second PC |
| `src/cable.rs`, `porta.rs`, `imagen.rs` | Their messages; clipboard; image decoding |

## Common changes

**A button.** Add a variant to `Accion`, draw it with `l.boton(...)`, and handle it: in `App::clic` (`src/app/raton.rs`) if it
is instant, or in `acciones::hacer` if it takes time. If it can't be undone, add it to `pide_confirmar` and the first click will
ask.

**A tab.** Add it to `Tab` and `TODAS` in `src/panel/mod.rs` (key, icon and name), say in `pestanas()` when it shows, write
`src/panel/tab_<name>.rs` and call it from `panel()`. Drawing functions run twice: once with `l.pinta == false` to measure and
once to paint, so they must not have side effects.

**A setting.** Add the field in `src/config.rs` with an English key through `serde(rename)`, give it a default that works, and
document it in `docs/configuration.md` and `config.example.json` (a test reads the example). Unknown keys are an error, so
that typos are noticed.

**A language.** Copy `src/idioma/en.rs`, translate the right column and add it to `IDIOMAS` in `src/idioma/mod.rs`.

## Things that are easy to get wrong

- Coordinates are in points and `l.esc` turns them into pixels. The `y` in text and icon calls is the **vertical center**.
- The first zone that contains the point wins the click. A big background zone goes last.
- A local variable called `t` hides the `t()` function. Rename it.
- `CHATS`, `INFO`, `D` and the others are plain mutexes. Don't call something that locks one while holding it, and don't hold
  one while talking to a process.
- The person's paths have spaces and accents. Test with them.
- On the command line of another PC the shell is CMD, not PowerShell. Never put text from outside in an SSH command without
  checking it, as `proyectos::servicio` does.
- In `chat.rs`, a permission answered with "always" must stay in that chat: only suggestions whose destination is `session` are
  accepted.

## Glossary

| Spanish | Meaning | Spanish | Meaning |
|---|---|---|---|
| acción | action | lienzo | canvas |
| adjunto | attachment | luces | lights |
| ajustes | remembered state | medios | media |
| alto / ancho | height / width | pastilla | the closed pill |
| anotar | write down | pendiente | task |
| avisar | notify the window | pestaña | tab |
| barra | bar, slider | pide | asks (for permission) |
| borde | edge | pinta | paint |
| caja | box | porta(papeles) | clipboard |
| clave | key, identifier | prueba | test |
| cuadro | frame | punto | dot |
| cuenta | account | quitar | remove |
| dibujo | drawing | ratón | mouse |
| encima | hovering | raya | divider line |
| envío | transfer | registro | log |
| escondido / oculto | hidden | remoto | the other PC |
| esfuerzo | effort | soltar | drop, release |
| foco | keyboard focus | subir / bajar | start / stop |
| guardar | save | teclado | keyboard |
| icono | icon | va | how it is going |
| lado | side, size | zona | clickable area |

## Before you finish

- The five checks above pass, and you looked at the pictures if anything visual changed.
- Docs say what the code does now: `README.md` and `README.es.md` together, `docs/`, and this file if you moved things.
- Say plainly what you didn't test, for example anything that needs hardware or a second PC you don't have.
- Don't commit, push or publish unless you were asked to.
