"""Pruebas de la ventana de verdad, sin tocar nada tuyo.

    python tests/ui.py target/release/notch.exe            todas (cerca de un minuto)
    python tests/ui.py target/release/notch.exe chat tasks  solo esas
    --monitor 1    en qué monitor (0 es el principal)
    --shots DIR    guarda fotos de cada pantalla (necesita Pillow)

El notch de prueba usa una carpeta temporal (`NOTCH_DIR`), un Claude de mentira y un mouse simulado: no abre programas, no mueve
tu mouse ni te quita el teclado. Si tienes algo a pantalla completa, no empieza.
"""
import argparse
import ctypes as C
import ctypes.wintypes as T
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

u = C.windll.user32
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
u.CreateWindowExW.restype = u.FindWindowW.restype = T.HWND
u.CreateWindowExW.argtypes = [T.DWORD, T.LPCWSTR, T.LPCWSTR, T.DWORD, *[C.c_int] * 4, T.HWND, T.HMENU, T.HINSTANCE, T.LPVOID]
u.PostMessageW.argtypes = [T.HWND, T.UINT, T.WPARAM, T.LPARAM]
C.windll.gdi32.CreateCompatibleDC.restype = C.windll.gdi32.CreateDIBSection.restype = u.GetDC.restype = C.c_void_p
C.windll.gdi32.CreateCompatibleDC.argtypes = C.windll.gdi32.DeleteDC.argtypes = C.windll.gdi32.DeleteObject.argtypes = [C.c_void_p]
C.windll.gdi32.CreateDIBSection.argtypes = [C.c_void_p, C.c_void_p, T.UINT, C.c_void_p, C.c_void_p, T.DWORD]
C.windll.gdi32.SelectObject.argtypes = u.ReleaseDC.argtypes = [C.c_void_p, C.c_void_p]
u.PrintWindow.argtypes = [T.HWND, C.c_void_p, T.UINT]
AQUI = Path(__file__).resolve().parent
WM_PRUEBA, MOVER, BAJA, SUBE, SALIR, RUEDA = 0x8009, 0x200, 0x201, 0x202, 0x2A3, 0x20A
ENTER, ESC, BORRAR, FIN, DERECHA = 13, 27, 8, 0x23, 0x27


def monitores():
    v = []
    tipo = C.WINFUNCTYPE(T.BOOL, T.HMONITOR, T.HDC, C.POINTER(T.RECT), T.LPARAM)
    u.EnumDisplayMonitors(None, None, tipo(lambda m, d, r, l: v.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0)
    return sorted(v, key=lambda r: (r[0], r[1]) != (0, 0))


class Notch:
    """El programa corriendo con su propia carpeta, y lo necesario para usarlo como lo usaría una persona."""

    def __init__(self, exe, monitor, fotos):
        self.exe, self.mon, self.fotos = Path(exe).resolve(), monitor, fotos
        self.dir = Path(tempfile.mkdtemp(prefix="notch-prueba-"))
        self.p, self.h, self.mal, self.bien = None, None, [], 0
        claude = self.dir / "claude.cmd"
        claude.write_text(f'@"{sys.executable}" -X utf8 "{AQUI / "fake_claude.py"}" %*\n', encoding="utf-8")
        self.env = {**os.environ, "NOTCH_DIR": str(self.dir), "NOTCH_SOLO": "1", "NOTCH_CLAUDE": str(claude)}

    # --- el programa
    def json(self, nombre, d=None):
        f = self.dir / nombre
        if d is not None:
            f.write_text(json.dumps(d, ensure_ascii=False), encoding="utf-8")
        return json.loads(f.read_text(encoding="utf-8")) if f.exists() else {}

    def abre(self, config=None, **estado):
        self.cierra()
        self.json("config.json", {"language": "en", **(config or {})})
        self.json("state.json", estado)
        self.p, self.h = subprocess.Popen([str(self.exe)], env=self.env), None
        assert self.espera(lambda: u.FindWindowW("NotchPrueba", None)), "no abrió"
        self.h = u.FindWindowW("NotchPrueba", None)
        if list(self.mon[:2]) != self.zonas()["mon"]:
            self.arrastra((self.mon[0] + self.mon[2]) // 2, self.mon[1] + 4)

    def cierra(self):
        if self.p:
            self.p.kill()
            self.p.wait()
            self.p = None
            self.espera(lambda: not u.FindWindowW("NotchPrueba", None))

    def espera(self, f, seg=6):
        t = time.time()
        while time.time() - t < seg:
            r = f()
            if r:
                return r
            time.sleep(0.03)
        return None

    def ver(self, que, ok):
        self.bien += bool(ok)
        if not ok:
            self.mal.append(que)
        print(("  ok   " if ok else "  FAIL ") + que, flush=True)

    # --- usarlo
    def msg(self, m, w=0, l=0):
        u.PostMessageW(self.h, m, w, l)

    def lugar(self):
        r = T.RECT()
        u.GetWindowRect(self.h, C.byref(r))
        return r.left, r.top, r.right, r.bottom

    def zonas(self):
        """Lo que se puede tocar ahora mismo, como `[[x1, y1, x2, y2], "Accion"]`, y cómo está la ventana."""
        f = self.dir / "zonas.json"
        f.unlink(missing_ok=True)
        self.msg(WM_PRUEBA, 3)

        def lee():
            try:
                return json.loads(f.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                return None

        return self.espera(lee) or {"zonas": [], "mon": None, "texto": "", "tab": "", "tipo": "", "abierto": False}

    def zona(self, accion):
        return next((r for r, a in self.zonas()["zonas"] if accion in a), None)

    @staticmethod
    def punto(x, y):
        return (int(y) & 0xFFFF) << 16 | (int(x) & 0xFFFF)

    def clic(self, accion, donde=0.5):
        def quieta():
            a = self.zona(accion)
            time.sleep(0.06)
            return a if a and a == self.zona(accion) else None  # que no se esté moviendo

        r = self.espera(quieta, 3)
        if not r:
            self.ver(f"existe el botón {accion}", False)
            return
        p = self.punto(r[0] + (r[2] - r[0]) * donde, (r[1] + r[3]) / 2)
        self.msg(BAJA, 1, p)
        self.msg(SUBE, 0, p)
        time.sleep(0.12)

    def escribe(self, t, *teclas):
        for c in t:
            self.msg(WM_PRUEBA, 4, ord(c))
        for k in teclas:
            self.msg(WM_PRUEBA, 5, k)
        time.sleep(0.1)

    def fija(self, si=True):
        """Lo deja abierto aunque el mouse no esté encima (o lo cierra)."""
        self.msg(WM_PRUEBA, int(si))
        time.sleep(0.6)

    def raton(self, x, y, m=MOVER, w=0):
        r = self.lugar()
        self.msg(WM_PRUEBA, 2, self.punto(x, y))
        self.msg(m, w, self.punto(x - r[0], y - r[1]))

    def sale(self):
        self.msg(WM_PRUEBA, 2, self.punto(30000, 30000))
        self.msg(SALIR)
        time.sleep(0.75)

    def arrastra(self, x, y):
        r = self.lugar()
        a = ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
        self.raton(*a, BAJA, 1)
        for i in range(1, 9):
            self.raton(a[0] + (x - a[0]) * i // 8, a[1] + (y - a[1]) * i // 8, MOVER, 1)
            time.sleep(0.02)
        self.raton(x, y, SUBE)
        time.sleep(0.3)
        self.sale()

    def suelta(self, orden, *rutas):
        """6 = archivos para el chat, 7 = para la otra PC, 9 = la carpeta elegida."""
        (self.dir / "soltar.txt").write_text("\n".join(map(str, rutas)), encoding="utf-8")
        self.msg(WM_PRUEBA, orden)
        time.sleep(0.2)

    def foto(self, nombre):
        if self.fotos:
            time.sleep(0.25)
            self.captura().save(self.fotos / f"{nombre}.png")

    def captura(self):
        """Solo lo que dibuja el notch: lo que tengas detrás en la pantalla no sale."""
        from PIL import Image

        x1, y1, x2, y2 = self.lugar()
        w, h, g = x2 - x1, y2 - y1, C.windll.gdi32
        pantalla = u.GetDC(None)
        dc = g.CreateCompatibleDC(pantalla)
        datos = C.c_void_p()
        cabeza = (C.c_uint32 * 10)(40, w, C.c_uint32(-h).value, 1 | 32 << 16)  # BITMAPINFOHEADER de 32 bits
        mapa = g.CreateDIBSection(dc, cabeza, 0, C.byref(datos), None, 0)
        g.SelectObject(dc, mapa)
        u.PrintWindow(self.h, dc, 2)
        g.GdiFlush()
        i = Image.frombuffer("RGB", (w, h), C.string_at(datos, w * h * 4), "raw", "BGRX", 0, 1)
        g.DeleteDC(dc)
        g.DeleteObject(mapa)
        u.ReleaseDC(None, pantalla)
        # Fuera de su silueta queda negro puro, que el notch no usa: se vuelve transparente
        alfa = i.convert("L", (1, 1, 1, 0)).point(lambda x: 255 if x else 0)
        i.putalpha(alfa)
        return i

    def log(self, nombre="notch.log"):
        f = self.dir / nombre
        return f.read_text(encoding="utf-8") if f.exists() else ""


# ---------------------------------------------------------------- las pruebas
def basics(n):
    """Sin configurar nada: qué se ve, abrir y cerrar con el mouse, y no robar el teclado."""
    n.abre()
    pestanas = [a for _, a in (n.fija() or n.zonas())["zonas"] if a.startswith("Pestana")]
    n.ver("solo salen las pestañas que sirven", pestanas == [f"Pestana({x})" for x in ("Musica", "Sonido", "Chat", "Pendientes", "Pc")])
    n.clic("Pestana(Pc)")
    n.espera(lambda: n.zona("Configurar"))
    time.sleep(1.2)
    n.foto("pc")
    n.ver("sin luces si no las pediste", not n.zona("Luz"))
    n.clic("Tiempo(300)")
    n.clic("Inicio(true)")
    n.ver("se puede abrir con Windows", n.espera(lambda: n.zona("Inicio(false)")))
    n.fija(False)
    n.ver("la pastilla muestra el temporizador", ":" in n.zonas()["texto"])
    n.foto("pill_timer")
    r = n.lugar()
    x, y = (r[0] + r[2]) // 2, r[1] + 12
    n.raton(x, y)
    n.ver("se abre al pasar el mouse", n.espera(lambda: n.zonas()["abierto"], 2))
    n.ver("no roba el teclado", u.GetForegroundWindow() != n.h)
    n.sale()
    n.ver("se cierra al salir", not n.zonas()["abierto"])
    n.raton(x, y)
    n.msg(SALIR)
    time.sleep(0.4)
    n.ver("pasar rápido no lo abre", not n.zonas()["abierto"])


def config(n):
    """`config.json` se lee solo al guardarlo, y un error no lo tumba."""
    n.abre()
    n.json("config.json", {"language": "es", "hidden_tabs": ["music", "tasks"]})
    n.fija()
    n.ver("oculta pestañas sin reiniciar", n.espera(lambda: not n.zona("Pestana(Pendientes)")))
    n.clic("Pestana(Pc)")
    n.foto("pc_es")
    (n.dir / "config.json").write_text('{"language": "es", ', encoding="utf-8")
    time.sleep(2.6)
    n.foto("config_error")
    n.ver("con un error sigue con lo de antes", not n.zona("Pestana(Musica)") and n.zona("Pestana(Pc)"))
    n.json("config.json", {"language": "en"})
    n.ver("corregido, sigue", n.espera(lambda: n.zona("Pestana(Musica)")))


def edges(n):
    """Se pega a tres bordes, recuerda el lugar y se esconde con algo a pantalla completa."""
    n.abre()
    x1, y1, x2, y2 = n.mon
    n.arrastra(x1 + 15, (y1 + y2) // 2)
    r = n.lugar()
    n.ver("se pega a la izquierda", r[0] == x1 and r[3] - r[1] > r[2] - r[0])
    n.foto("pill_left")
    n.arrastra(x2 - 15, (y1 + y2) // 2)
    n.ver("se pega a la derecha", n.lugar()[2] == x2)
    n.fija()
    r = n.lugar()
    n.ver("ahí se abre hacia adentro", r[2] == x2 and r[2] - r[0] > 400)
    guardado = n.json("state.json")
    n.ver("guarda el borde", guardado["borde"] == "right")
    n.cierra()
    n.abre(**guardado)
    n.ver("al volver a abrir está ahí", n.lugar()[2] == x2)
    n.arrastra((x1 + x2) // 2, y1 + 4)
    tapa = u.CreateWindowExW(0x80000, "Static", "notch-tapa", 0x80000000, x1, y1, x2 - x1, y2 - y1, None, None, None, None)
    u.SetLayeredWindowAttributes(tapa, 0, 1, 2)
    u.SetWindowRgn(tapa, C.windll.gdi32.CreateRectRgn(0, 0, 0, 0), 0)  # cuenta como pantalla completa, pero no se ve
    u.ShowWindow(tapa, 4)
    n.ver("con algo a pantalla completa se esconde", n.espera(lambda: not u.IsWindowVisible(n.h), 3))
    u.DestroyWindow(tapa)
    n.ver("y vuelve al terminar", n.espera(lambda: u.IsWindowVisible(n.h), 3))


def chat(n):
    """Mensajes, permisos, preguntas, límites, modelo y archivos, con el Claude de mentira."""
    trabajo = n.dir / "acme"
    trabajo.mkdir(exist_ok=True)
    perfil = str(n.dir / "perfil-trabajo")
    n.abre({"accounts": [{"name": "Work", "folder": str(trabajo), "profile": perfil}]}, pestana="chat")
    n.fija()
    n.foto("chat_empty")
    n.clic('Cuenta("Work")')
    n.escribe("Fix the contact formm", BORRAR, ENTER)
    n.ver("responde", n.espera(lambda: '"mensajes"' in "".join(f.read_text("utf-8") for f in (n.dir / "chats").glob("1*.json"))))
    time.sleep(0.6)
    n.foto("chat")
    abiertos = [x for x in map(json.loads, n.log("claude.log").splitlines()) if "stream-json" in x.get("args", [])]
    n.ver("con la cuenta y la carpeta elegidas", any((x["perfil"], Path(x["carpeta"])) == (perfil, trabajo) for x in abiertos))
    n.ver("le llega lo escrito", "Fix the contact form" in n.log("claude.log") and "formm" not in n.log("claude.log"))
    n.clic('Cuenta("Claude")')
    n.escribe("I need permission", ENTER)
    n.ver("pide permiso con botones", n.espera(lambda: n.zona("Permiso(true, true)")))
    n.foto("chat_permission")
    n.clic("Permiso(true, true)")
    n.ver("el permiso vale solo para ese chat", n.espera(lambda: "updatedPermissions" in n.log("claude.log")) and "localSettings" not in n.log("claude.log"))
    n.clic("NuevoChat")
    n.escribe("a question", ENTER)
    n.ver("pregunta con opciones", n.espera(lambda: n.zona("Opcion")))
    n.foto("chat_question")
    n.clic('Opcion("Green")')
    n.ver("y le llega la elegida", n.espera(lambda: '"Green"' in n.log("claude.log")))
    n.clic("Menu(Limites)")
    time.sleep(0.4)
    n.foto("chat_limits")
    n.clic("Menu(Modelo)")
    n.foto("chat_models")
    n.clic('Modelo("sonnet")')
    n.ver("cambia de modelo", n.espera(lambda: any("set_model" in x and "sonnet" in x for x in n.log("claude.log").splitlines())))
    archivo = n.dir / "notas.txt"
    archivo.write_text("hola", encoding="utf-8")
    n.suelta(6, archivo)
    n.ver("se le pueden dar archivos", n.espera(lambda: n.zona("QuitarAdjunto(0)")))
    n.clic("NuevoChat")
    n.escribe("slow", ENTER)
    n.espera(lambda: n.zona("Parar"))
    n.escribe("", ESC)
    if not n.espera(lambda: (z := n.zonas()) and not z["abierto"] and z["texto"] == "Claude"):
        print("      se ve:", {k: v for k, v in (n.zonas() or {}).items() if k != "zonas"})
    n.ver("Esc lo cierra y sigue trabajando", not n.zonas()["abierto"] and n.zonas()["texto"] == "Claude")
    time.sleep(0.4)
    n.foto("pill_chat")


def viewer(n):
    """Las fotos y los videos del chat se ven en grande dentro del notch."""
    raiz = Path(__file__).resolve().parent
    n.abre({}, pestana="chat")
    n.fija()
    n.escribe(f"show {raiz.parent / 'docs' / 'img' / 'notch.png'} + {raiz / 'sample.mp4'}", ENTER)
    n.espera(lambda: n.zona("sample.mp4"))
    time.sleep(0.8)
    ancho = n.lugar()[2] - n.lugar()[0]
    n.clic("notch.png")
    n.ver("la foto se abre en grande", n.espera(lambda: n.zona("Visor(Zoom)") and n.lugar()[2] - n.lugar()[0] > ancho + 100))
    n.foto("viewer_image")
    n.escribe("", DERECHA)
    n.ver("con la flecha pasa al video", n.espera(lambda: n.zona("Visor(Pausa)") and n.zona("VisorBarra")))
    time.sleep(0.8)
    n.foto("viewer_video")
    n.clic("Visor(Pausa)")
    n.clic("AbrirAfuera")
    n.ver("se puede abrir en otro programa", n.espera(lambda: "sample.mp4" in n.log("notch.log")))
    n.escribe("", ESC)
    n.ver("Esc vuelve al chat", n.espera(lambda: n.zona("sample.mp4") and not n.zona("Visor")) and n.zonas()["abierto"])


def accounts(n):
    """Agregar, entrar y quitar una cuenta de Claude."""
    carpeta = n.dir / "sitio de María"
    carpeta.mkdir(exist_ok=True)
    n.abre({"projects_folder": str(n.dir)}, pestana="chat")
    n.fija()
    n.clic("Cuentas")
    cuentas = lambda: n.json("config.json").get("accounts", [])
    n.clic("Campo", 0.3)
    n.escribe("Claude")
    n.suelta(9, carpeta)
    n.clic("AgregarCuenta")
    time.sleep(0.5)
    n.ver("no repite un nombre", not cuentas())
    n.escribe("", *[BORRAR] * 6)
    n.escribe("María")
    n.clic("AgregarCuenta")
    n.ver("la agrega con su carpeta y su perfil", n.espera(cuentas) and cuentas()[0]["folder"] == str(carpeta) and Path(cuentas()[0]["profile"]).is_dir())
    n.ver("sin perder lo demás del archivo", n.json("config.json")["projects_folder"] == str(n.dir))
    n.clic('Entrar("María")')
    n.ver("inicia sesión", n.espera(lambda: list(n.dir.glob("sesion-maria"))))
    time.sleep(0.8)
    n.foto("accounts")
    n.clic('QuitarCuenta("María")')
    n.ver("quitar pide confirmar", len(cuentas()) == 1)
    n.clic('QuitarCuenta("María")')
    n.ver("y la quita", n.espera(lambda: not cuentas()))


def tasks(n):
    """Notas, y dárselas a un agente."""
    for x in ("website", "store", ".oculta"):
        (n.dir / "proyectos" / x).mkdir(parents=True, exist_ok=True)
    n.abre({"projects_folder": str(n.dir / "proyectos")}, pestana="tasks")
    lista = lambda: n.json("tasks.json") or []
    n.fija()
    n.clic("Campo", 0.3)
    for t in ("Buy the domain", "Check that the contact form sends its emails", "Fix the menu"):
        n.escribe(t, ENTER)
    n.ver("guarda tres", n.espera(lambda: len(lista()) == 3) and lista()[0]["texto"] == "Fix the menu")
    n.clic("EditarPendiente", 0.4)
    n.escribe("", FIN)
    n.escribe(" on phones", ENTER)
    n.ver("se pueden cambiar", n.espera(lambda: lista()[0]["texto"] == "Fix the menu on phones"))
    n.clic("Asignar")
    n.foto("tasks_assign")
    destinos = [a for _, a in n.zonas()["zonas"] if a.startswith("Asigna(")]
    n.ver("ofrece tus proyectos", len(destinos) == 3 and not any("oculta" in a for a in destinos))
    n.clic('nombre: "website"')
    n.ver("un agente lo hace en esa carpeta", n.espera(lambda: "website" in n.log("claude.log")))
    time.sleep(1.2)
    n.foto("tasks")
    n.clic("Hecho(")
    n.clic("BorrarHechos")
    n.ver("borrar pide confirmar", len(lista()) == 3)
    n.clic("BorrarHechos")
    n.ver("y borra los hechos", n.espera(lambda: len(lista()) == 2))


def projects(n):
    """Subir, bajar y avisar si uno se cae. (Los comandos de verdad los prueba `cargo test`.)"""
    p = [{"name": "Website", "start": "npm run dev", "open": "http://localhost:3000"}, {"name": "API", "ssh": "server", "service": "api"}]
    n.abre({"projects": p}, pestana="projects")
    n.fija()
    n.clic('Subir("Website")')
    n.ver("sube", n.espera(lambda: "subir Website" in n.log()))
    (n.dir / "Website").touch()
    n.clic("Pestana(Musica)")  # en las pruebas, un archivo con su nombre es que está corriendo
    n.clic("Pestana(Proyectos)")
    n.clic('Subir("API")')
    n.ver("se ve corriendo", n.espera(lambda: n.zona('Bajar("Website")')))
    n.foto("projects")
    n.clic('Bajar("Website")')
    n.ver("bajar pide confirmar", "bajar Website" not in n.log())
    n.clic('Abrir("http://localhost:3000")')
    n.ver("abre su página", n.espera(lambda: "abrir http://localhost:3000" in n.log()))
    n.fija(False)
    (n.dir / "Website").unlink()
    n.msg(WM_PRUEBA, 1)  # abrirlo un instante hace que pregunte otra vez
    n.msg(WM_PRUEBA, 0)
    n.ver("avisa si se cae", n.espera(lambda: "Website" in n.zonas()["texto"]))
    n.foto("pill_down")


def remote(n):
    """La otra PC, con `notch-remote.exe` corriendo aquí mismo en vez de por SSH."""
    exe = n.exe.with_name("notch-remote.exe")
    recibe, llegan, raton = n.dir / "recibidos", n.dir / "llegan", n.dir / "mouse.txt"
    llegan.mkdir(exist_ok=True)
    n.env |= {"NOTCH_REMOTO": str(exe), "NOTCH_PRUEBA": "_p", "NOTCH_RECIBIDOS": str(recibe), "NOTCH_SIN_MOUSE": str(raton)}
    vivos = lambda: "notch-remote" in subprocess.run(["tasklist", "/fi", "imagename eq notch-remote.exe"], capture_output=True).stdout.decode("cp850", "replace")
    n.abre({"remote": {"ssh": "nadie", "name": "Laptop", "rdp": "LAPTOP", "inbox": str(llegan)}}, pestana="remote")
    n.fija()
    n.ver("sin usarla no corre nada", not vivos())
    carpeta = n.dir / "envío"
    (carpeta / "sub" / "vacía").mkdir(parents=True, exist_ok=True)
    (carpeta / "sub" / "a.txt").write_text("hola", encoding="utf-8")
    foto = carpeta / "Foto ñandú.bin"
    foto.write_bytes(os.urandom(20 << 20))
    n.suelta(7, foto)
    n.ver("llega un archivo", n.espera(lambda: (recibe / foto.name).exists(), 15))
    huella = lambda f: hashlib.sha256(f.read_bytes()).digest()
    n.ver("idéntico", huella(recibe / foto.name) == huella(foto))
    n.suelta(7, foto, carpeta)
    n.ver("no pisa el que ya estaba", n.espera(lambda: (recibe / "Foto ñandú (2).bin").exists(), 15))
    n.ver("carpetas enteras", n.espera(lambda: (recibe / "envío/sub/a.txt").exists() and (recibe / "envío/sub/vacía").is_dir(), 15))
    time.sleep(0.5)
    n.foto("remote")
    subprocess.run([exe, "mandar", llegan, foto], env=n.env, timeout=20, check=True)
    n.fija(False)
    n.ver("lo que manda la otra se anuncia", (llegan / foto.name).exists() and n.espera(lambda: "Laptop" in n.zonas()["texto"]))
    n.fija()
    n.clic("Pestana(Remoto)")
    n.clic("VerRemoto(true)")
    n.ver("se ve su pantalla", n.espera(lambda: n.zona("Pantalla"), 10))
    n.clic("Pantalla")
    n.escribe("ñ", ENTER)
    n.ver("y le llegan el mouse y las teclas", n.espera(lambda: raton.exists() and "tecla 13" in raton.read_text()))
    n.fija(False)
    n.ver("al cerrar el notch se apaga sola", n.espera(lambda: not vivos()))


PRUEBAS = [basics, config, edges, chat, viewer, accounts, tasks, projects, remote]


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("exe")
    a.add_argument("tests", nargs="*", metavar="test", help=" ".join(p.__name__ for p in PRUEBAS))
    a.add_argument("--monitor", type=int, default=0)
    a.add_argument("--shots", type=Path)
    o = a.parse_args()
    estado = C.c_int()
    C.windll.shell32.SHQueryUserNotificationState(C.byref(estado))
    if estado.value in (2, 3, 4):
        sys.exit("Hay algo a pantalla completa: no empiezo para no estorbar.")
    if o.shots:
        o.shots.mkdir(parents=True, exist_ok=True)
    n = Notch(o.exe, monitores()[o.monitor], o.shots)
    try:
        for p in PRUEBAS:
            if not o.tests or p.__name__ in o.tests:
                print(f"{p.__name__}: {p.__doc__.splitlines()[0]}")
                p(n)
        n.ver("sin errores en el registro", not [x for x in n.log().splitlines() if "PANICO" in x or "dibujo:" in x])
    finally:
        n.cierra()
        n.espera(lambda: shutil.rmtree(n.dir, ignore_errors=True) or not n.dir.exists())  # el Claude de mentira tarda en irse
    print(f"{n.bien} ok, {len(n.mal)} fail" + "".join(f"\n  - {x}" for x in n.mal))
    sys.exit(bool(n.mal))


if __name__ == "__main__":
    main()
