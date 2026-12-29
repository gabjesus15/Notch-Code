"""Graba la animación de la portada con datos inventados: python tests/demo.py target/release/notch.exe docs/img/demo.gif

Necesita Pillow. Usa el mismo notch de prueba que `ui.py`, así que no toca nada tuyo.
"""
import shutil
import sys
import threading
import time
from pathlib import Path

import ui
from PIL import Image

ANCHO, ALTO, CADA = 700, 600, 0.07
CASA = Path("C:/Users/Public/notch-demo")  # se ve en la animación: que no salga tu usuario


def fondo():
    i = Image.new("RGB", (1, ALTO))
    for y in range(ALTO):
        i.putpixel((0, y), (44 + y // 20, 62 + y // 12, 104 + y // 9))
    return i.resize((ANCHO, ALTO))


def main():
    n = ui.Notch(sys.argv[1], ui.monitores()[int(sys.argv[3]) if len(sys.argv) > 3 else 0], None)
    base, cuadros, sigue = fondo(), [], True

    def graba():
        while sigue:
            t = time.time()
            i, q = n.captura(), base.copy()
            q.paste(i, ((ANCHO - i.width) // 2, 0), i)
            cuadros.append((q, t))
            time.sleep(max(0, CADA - (time.time() - t)))

    try:
        for x in ("website", "store", "acme"):
            (CASA / x).mkdir(parents=True)
        sitio = {"name": "Website", "start": "npm run dev", "open": "http://localhost:3000"}
        api = {"name": "API", "ssh": "server", "service": "api"}
        cuenta = {"name": "Work", "folder": str(CASA / "acme"), "profile": str(n.dir / "perfil")}
        n.abre({"projects_folder": str(CASA), "projects": [sitio, api], "accounts": [cuenta]}, pestana="tasks")
        (n.dir / "Website").touch()
        n.fija()
        for t in ("Buy the domain", "Reply to the client", "Fix the menu on phones"):
            n.escribe(t)
            n.escribe("", ui.ENTER)
        n.fija(False)
        hilo = threading.Thread(target=graba)
        hilo.start()
        time.sleep(0.8)
        n.fija()
        time.sleep(0.7)
        n.clic("Asignar")
        time.sleep(1.0)
        n.clic('nombre: "website"')
        time.sleep(0.9)
        n.clic("Pestana(Chat)")
        n.clic('Cuenta("Work")')
        for c in "Fix the contact form":
            n.escribe(c)
        n.escribe("", ui.ENTER)
        time.sleep(3.6)
        n.clic("Pestana(Proyectos)")
        time.sleep(1.6)
        n.fija(False)
        time.sleep(0.8)
        sigue = False
        hilo.join()
    finally:
        sigue = False
        n.cierra()
        n.espera(lambda: [shutil.rmtree(x, ignore_errors=True) for x in (n.dir, CASA)] and not CASA.exists())
    # Los cuadros iguales se juntan en uno que dura más
    juntos = []
    for (i, t), sig in zip(cuadros, [*(c[1] for c in cuadros[1:]), cuadros[-1][1] + 1.2]):
        ms = (sig - t) * 1000
        if juntos and juntos[-1][0].tobytes() == i.tobytes():
            juntos[-1][1] += ms
        else:
            juntos.append([i, ms])
    muestra = Image.new("RGB", (ANCHO, ALTO * 8))
    for k in range(8):
        muestra.paste(juntos[k * (len(juntos) - 1) // 7][0], (0, k * ALTO))
    paleta = muestra.quantize(256, Image.Quantize.MAXCOVERAGE)
    v = [i.quantize(palette=paleta, dither=Image.Dither.NONE) for i, _ in juntos]
    v[0].save(sys.argv[2], save_all=True, append_images=v[1:], duration=[max(20, round(ms / 10) * 10) for _, ms in juntos], loop=0, optimize=True)
    print(len(v), "cuadros")


main()
