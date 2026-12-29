"""Un Claude Code de mentira: habla el mismo idioma (JSON por líneas) sin gastar nada ni usar ninguna cuenta.

Lo que contesta depende del mensaje: "permission" pide permiso, "question" pregunta, "slow" tarda, "show <ruta> + <ruta>" muestra un
archivo, y cualquier otra cosa recibe una respuesta con formato. Todo lo que recibe queda en `claude.log`.
"""
import json
import os
import sys
import time

DIR = os.environ["NOTCH_DIR"]
NIVELES = ["low", "medium", "high", "xhigh", "max"]
MODELOS = [
    ("default", "claude-opus-5-6", "Default", "Opus 5.6 · For complex work"),
    ("opus", "claude-opus-5-6", "Opus", "Opus 5.6 · For complex work"),
    ("sonnet", "claude-sonnet-5-6", "Sonnet", "Sonnet 5.6 · Most efficient"),
    ("haiku", "claude-haiku-5-5", "Haiku", "Haiku 5.5 · Fastest"),
]


def anota(x):
    with open(os.path.join(DIR, "claude.log"), "a", encoding="utf-8") as f:
        f.write(json.dumps(x, ensure_ascii=False) + "\n")


def manda(x):
    sys.stdout.write(json.dumps(x) + "\n")
    sys.stdout.flush()


def habla(texto):
    manda({"type": "stream_event", "event": {"type": "message_start"}})
    for i in range(0, len(texto), 6):
        delta = {"type": "text_delta", "text": texto[i : i + 6]}
        manda({"type": "stream_event", "event": {"type": "content_block_delta", "delta": delta}})
        time.sleep(0.01)
    manda({"type": "assistant", "message": {"content": [{"type": "text", "text": texto}]}})


def termina():
    manda({"type": "result", "is_error": False, "result": "x"})


def usa(herramienta, entrada):
    manda({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": herramienta, "input": entrada}]}})


def pide(id, herramienta, entrada, **mas):
    r = {"subtype": "can_use_tool", "tool_name": herramienta, "input": entrada, **mas}
    manda({"type": "control_request", "request_id": id, "request": r})


def sesion(orden):
    f = os.path.join(DIR, "sesion-" + os.path.basename(os.environ.get("CLAUDE_CONFIG_DIR", "principal")))
    if orden == "login":
        time.sleep(0.8)
        open(f, "w").close()
    ya = os.path.exists(f) or f.endswith("principal")
    plan, correo = ("pro", "test@example.com") if ya else (None, None)
    print(json.dumps({"loggedIn": ya, "email": correo, "subscriptionType": plan}))
    sys.exit(0 if ya else 1)


def control(d, puesto):
    q, ahora = d["request"], time.time()
    iso = lambda t: time.strftime("%Y-%m-%dT%H:%M:%S+00:00", time.gmtime(t))
    r = {}
    match q["subtype"]:
        case "initialize":
            claves = ("value", "resolvedModel", "displayName", "description")
            r = {"models": [{**dict(zip(claves, m)), "supportedEffortLevels": NIVELES} for m in MODELOS]}
        case "set_model":
            puesto["model"] = next((m[1] for m in MODELOS if m[0] == q["model"]), q["model"])
        case "apply_flag_settings":
            puesto["effort"] = q["settings"]["effortLevel"] or "medium"
        case "get_settings":
            r = {"applied": puesto}
        case "get_usage":
            horas, dias = {"utilization": 23, "resets_at": iso(ahora + 7200)}, {"utilization": 54, "resets_at": iso(ahora + 2e5)}
            r = {"rate_limits": {"five_hour": horas, "seven_day": dias, "seven_day_opus": None}}
        case "get_context_usage":
            r = {"totalTokens": 82185, "maxTokens": 1000000}
    listo = {"subtype": "success", "request_id": d["request_id"], "response": r}
    manda({"type": "control_response", "response": listo})
    if q["subtype"] == "interrupt":
        termina()


def mensaje(d):
    c = d["message"]["content"]
    t = c if isinstance(c, str) else c[-1].get("text", "")
    manda({"type": "system", "subtype": "init", "session_id": f"ses-{os.getpid()}"})
    if "permission" in t:
        usa("Bash", {"command": "npm run build"})
        reglas = [{"type": "addRules", "destination": x} for x in ("session", "localSettings")]
        return pide("r1", "Bash", {"command": "npm run build"}, permission_suggestions=reglas)
    if "question" in t:
        op = [{"label": "Blue", "description": "Matches the header"}, {"label": "Green", "description": "Stands out more"}]
        return pide("r2", "AskUserQuestion", {"questions": [{"question": "Which color for the button?", "options": op}]})
    if "slow" in t:
        return habla("On it…")
    if t.startswith("show "):
        habla("Here it is:\n" + "\n".join(f"SHOW_IMAGE: {x}" for x in t[5:].split(" + ")))
        return termina()
    usa("Read", {"file_path": "src/form.ts"})
    habla(
        "## Done\nThe form now **saves correctly**. I changed two things:\n- The button calls `send()` instead of `submit()`\n"
        "- Accents work: ñ, á, ¿?\n\n```\nnpm run build\n```\nShall I publish it?"
    )
    termina()


anota({"perfil": os.environ.get("CLAUDE_CONFIG_DIR"), "args": sys.argv[1:], "carpeta": os.getcwd()})
if sys.argv[1:2] == ["auth"]:
    sesion(sys.argv[2])
puesto = {"model": MODELOS[0][1], "effort": "medium"}
for linea in sys.stdin:
    d = json.loads(linea)
    anota(d)
    match d["type"]:
        case "control_request":
            control(d, puesto)
        case "control_response":
            habla("Great, done.")
            termina()
        case "user":
            mensaje(d)
