<div align="center">

# Notch Code

**Un notch para Windows que maneja tus agentes de IA, tu música y tus servidores.**<br>
Nativo, en Rust. 1,5 MB. Hecho para que lo copies: dáselo a un agente y arma el tuyo.

[![CI](https://github.com/gabjesus15/Notch-Code/actions/workflows/ci.yml/badge.svg)](https://github.com/gabjesus15/Notch-Code/actions/workflows/ci.yml)
[![MIT](https://img.shields.io/badge/license-MIT-5dcaa5)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-85b7eb)
![Rust](https://img.shields.io/badge/Rust-native-ef9f27)

[English](README.md) · [Haz el tuyo](docs/make-your-own.md) · [Guía para agentes](AGENTS.md) · [Configuración](docs/configuration.md) · [Cómo está hecho](docs/architecture.md)

![El notch se abre, le da un pendiente a un agente, habla con Claude y muestra los proyectos](docs/img/demo.gif)

</div>

Una pastilla negra vive en el borde de tu pantalla. Pasas el mouse y se abre: chats con Claude Code, pendientes que le das a un
agente, tus servidores, música, mezclador de volumen y hasta otra PC. Te alejas y vuelve a ser una pastilla.

- **Agentes sin terminal.** Varias cuentas de Claude a la vez, botones de permiso, imágenes y videos, y lo que te queda de tus
  límites. Cuando un agente termina o te necesita, la pastilla te lo dice.
- **Ligero de verdad.** Un solo programa de 1,5 MB. Cerrado medimos 0,3 % de un núcleo del procesador y 12 MB de memoria propia.
  Sin Electron, sin navegador por dentro, sin servicios de fondo.
- **Sabe cuándo desaparecer.** Con un juego o video a pantalla completa se esconde y deja de pedir datos. Nunca te roba el teclado.
- **Fácil de hacer tuyo.** Cuatro dependencias, un archivo por pestaña y unas pruebas de la ventana que un agente corre solo, sin
  tocar tu PC.

## Qué trae

| Pestaña | Qué tienes | Aparece cuando |
|---|---|---|
| **Música** | Portada, avance, controles y volumen de lo que suene (Spotify, el navegador, cualquier programa) | siempre |
| **Sonido** | Volumen general, micrófono, cada programa y por dónde suena | siempre |
| **Chat** | Chats con [Claude Code](https://claude.com/claude-code): varias cuentas a la vez, fotos y videos que se ven ahí mismo, botones de permiso, modelo, esfuerzo y lo que te queda de tus límites | tienes Claude Code |
| **Pendientes** | Notas que le puedes dar a un agente, que trabaja en el proyecto que elijas | siempre |
| **Proyectos** | Subir, bajar, abrir y ver el registro de tus servidores, aquí o en otro equipo por SSH | pones alguno |
| **Otra PC** | Mandar archivos, compartir el portapapeles, ver y manejar su pantalla, todo por SSH | la configuras |
| **Esta PC** | Procesador, memoria, gráfica NVIDIA, discos, un temporizador y las opciones | siempre |

Se arrastra al borde de arriba, izquierdo o derecho de cualquier monitor, y recuerda el lugar. Está en español y en inglés,
según tu Windows.

![Un chat, los pendientes y los proyectos abiertos, y la pastilla cerrada](docs/img/notch.png)

## Empieza en dos minutos

**Solo usarlo:** baja `notch.exe` de [Releases](../../releases/latest), ponlo en una carpeta suya y ábrelo. Necesitas Windows 10 u
11 (64 bits) y nada más. No está firmado, así que Windows puede avisarte la primera vez.

**Compilarlo tú**, con [Rust](https://rustup.rs) 1.88 o más nuevo:

```powershell
git clone https://github.com/gabjesus15/Notch-Code.git
cd Notch-Code
cargo run --release
```

Eso es todo: funciona sin configurar nada. En **Esta PC** puedes hacer que abra con Windows, abrir sus opciones o salir.

Para los chats necesitas además [Claude Code](https://claude.com/claude-code) instalado y con tu sesión iniciada. Usan tu propia
cuenta de Claude y sus límites.

## Haz tu propio notch

Este repo está pensado como punto de partida. Lo difícil de un notch en Windows ya está hecho: ventana transparente siempre
visible, animaciones con resorte, varios monitores y escalas, detectar pantalla completa, no robar el teclado, y dibujar texto e
iconos sin un framework.

Haz un fork, ábrelo con tu agente y dile qué quieres:

> Lee AGENTS.md. Quiero mi propio notch a partir de este proyecto: deja música y pendientes, quita lo demás, hazlo verde y agrega
> una pestaña con el clima de mi ciudad. Corre las revisiones y muéstrame las fotos de tests/ui.py.

| Quieres… | Empieza en |
|---|---|
| Ocultar pestañas, agregar proyectos o cuentas | `config.json`, [sin tocar código](docs/configuration.md) |
| Cambiar colores, tamaños y forma | `src/lienzo.rs` |
| Agregar o quitar una pestaña | `src/panel/`, un archivo cada una |
| Cambiar lo que dice la pastilla cerrada | `src/app/pastilla.rs` |
| Conectar otro agente de IA | `src/chat.rs` |

[docs/make-your-own.md](docs/make-your-own.md) lo explica paso a paso (en inglés), con más mensajes para copiar.

## ¿Es para ti?

**Sí, si** usas Windows y quieres un notch, una isla dinámica o un panel pequeño siempre a mano; si usas Claude Code y quieres sus
chats cerca; o si buscas un ejemplo real y legible de una app nativa con Rust y Direct2D para partir de ahí.

**No, si** necesitas macOS o Linux (usa Windows directamente), una interfaz web que se cambie con CSS, o chats con un agente que
no sea Claude Code sin escribir código.

## Opciones

**Esta PC → Configurar** abre `%APPDATA%\Notch\config.json`. Los cambios se aplican al guardar. Todas las opciones están en
[docs/configuration.md](docs/configuration.md) (en inglés) y hay un ejemplo completo en [config.example.json](config.example.json).
Para conectar otra PC, mira [docs/remote.md](docs/remote.md).

## Privacidad

- Sin telemetría ni cuentas propias. El notch no hace ninguna petición a internet.
- Sí abre programas que las hacen, solo si los usas: Claude Code para los chats y el `ssh` de Windows para tus servidores y tu
  otra PC, con tus llaves y tu `~/.ssh/config`.
- Los chats, los pendientes y las opciones se quedan en `%APPDATA%\Notch`. Nunca ve ni guarda contraseñas.
- `start`, `stop`, `check` y `log` en `config.json` son comandos que corren con tus permisos. Trata ese archivo como un
  programa: no pegues uno de alguien en quien no confías.

## Mejorarlo

Las mejoras son bienvenidas, a mano o con un agente. [CONTRIBUTING.md](CONTRIBUTING.md) dice cómo, y [AGENTS.md](AGENTS.md) tiene el
mapa del código, las reglas, el significado de los nombres y cómo probar sin tocar nada de tu PC.

## La versión de quien lo hizo

Este proyecto sale de un notch hecho a la medida de una persona y de los equipos de su casa. **Esa versión es especial y sigue
existiendo aparte**: está conectada a una bandeja de trabajos, corridas nocturnas y automatizaciones que solo tienen sentido
ahí. Por eso no está publicada, y no es el mismo programa.

Este repositorio es la versión general. Lo personal se volvió una opción o se quedó fuera, así que quizá veas en una captura o
video de la original algo que aquí no está. Cada una avanza por su lado.

## Gracias

Las ideas, no el código, vienen también de otros notch: PixelPerch, skylight, agentbro, vibe-notch, DynamicRust, boring.notch,
Fuyu y EchoIsland.

Es un proyecto independiente, sin relación con Anthropic, Spotify, NVIDIA, MSI, EVGA ni Redragon.

## Licencia

[MIT](LICENSE): úsalo, cámbialo y véndelo si quieres. Solo conserva el aviso de autoría.
