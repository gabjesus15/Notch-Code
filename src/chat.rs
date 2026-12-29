//! Chats con Claude dentro del notch: cada uno es un Claude Code sin ventana, con su cuenta y su carpeta.
//! Las conversaciones se guardan en la carpeta del notch (`chats`). Nunca se mezclan: un proceso por chat.
use crate::config::{self, CASA, DIR};
use crate::idioma::{t, tf};
use crate::tiempo::{ahora_utc, de_iso};
use crate::util::{SIN_VENTANA, log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quien {
    Yo,
    Claude,
    Paso,
    Nota,
}
#[derive(Clone)]
pub struct Mensaje {
    pub quien: Quien,
    pub texto: String,
    pub archivos: Vec<String>,
}
/// Algo que Claude espera de ti: un permiso, o preguntas con opciones.
#[derive(Clone)]
pub struct Pide {
    id: String,
    entrada: Value,
    pub herramienta: String,
    pub detalle: String,
    pub preguntas: Vec<(String, Vec<(String, String)>)>,
    pub respuestas: Vec<String>,
    pub siempre: Option<Value>,
}
#[derive(Clone, PartialEq)]
pub enum Estado {
    Libre,
    Trabaja(String),
}
pub struct Chat {
    pub id: u64,
    pub cuenta: String,
    pub titulo: String,
    pub mensajes: Vec<Mensaje>,
    pub parcial: String,
    pub estado: Estado,
    pub pide: Option<Pide>,
    pub sin_leer: bool,
    pub desde: Option<Instant>,
    /// Vacio = lo que use esa cuenta por su lado. `aplicado` es lo que Claude dice estar usando; `contexto`, tokens
    /// usados y los que caben.
    pub modelo: String,
    pub esfuerzo: String,
    pub aplicado: Option<(String, String)>,
    pub contexto: Option<(u64, u64)>,
    /// Donde trabaja, si no es la carpeta de su cuenta.
    pub carpeta: String,
    sesion: Option<String>,
    proc: Option<(Child, ChildStdin)>,
    vuelta: u32,
    usado: Instant,
    cancelado: bool,
}
#[derive(Clone)]
pub struct Cuenta {
    pub nombre: String,
    pub carpeta: String,
    pub perfil: Option<PathBuf>,
}
impl Cuenta {
    /// Le dice a Claude con que sesion trabajar.
    pub fn entorno(&self, o: &mut Command) {
        match &self.perfil {
            Some(p) => o.env("CLAUDE_CONFIG_DIR", p),
            None => o.env_remove("CLAUDE_CONFIG_DIR"),
        };
    }
}
/// El nombre de la cuenta de siempre, la que usa Claude Code en una terminal.
pub const PRINCIPAL: &str = "Claude";

pub static CHATS: Mutex<Vec<Chat>> = Mutex::new(vec![]);
/// Avisos para la pastilla: (chat, titulo, detalle, pide algo).
pub static AVISOS: Mutex<Vec<(u64, String, String, bool)>> = Mutex::new(vec![]);
#[derive(Clone)]
pub struct Modelo {
    pub valor: String,
    pub nombre: String,
    pub id: String,
    pub esfuerzos: Vec<String>,
    /** Se cobra con créditos, fuera del plan. */
    pub aparte: bool,
}
impl Modelo {
    /// El que se usa si no eliges ninguno.
    pub fn automatico(&self) -> bool {
        self.valor.is_empty()
    }
    pub fn detalle(&self) -> String {
        let d = match self.valor.as_str() {
            "" => t("el recomendado para esta cuenta"),
            "opus" => t("para trabajo difícil; gasta más"),
            "sonnet" => t("para lo de diario; rinde más"),
            "haiku" => t("el más rápido y el que menos gasta"),
            "fable" => t("el más potente"),
            _ => "",
        };
        [d, if self.aparte { t("se paga aparte, con créditos") } else { "" }]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}
/// Lo que se sabe de cada cuenta: sus modelos, lo ultimo que elegiste y sus limites (clave, usado de 0 a 1, cuando se
/// renueva).
#[derive(Clone, Default)]
pub struct Info {
    pub modelos: Vec<Modelo>,
    pub limites: Vec<(String, f32, i64)>,
    pub visto: i64,
    modelo: String,
    esfuerzo: String,
}
pub static INFO: LazyLock<Mutex<BTreeMap<String, Info>>> = LazyLock::new(Default::default);
static AVISA: OnceLock<fn()> = OnceLock::new();
static GUARDA: LazyLock<PathBuf> = LazyLock::new(|| DIR.join("chats"));
/// Va en ingles porque lo lee Claude; el contesta en el idioma en que le escriban.
const SISTEMA: &str = "You are talking to the user through a small chat on their desktop (the Notch app). \
    Reply in the user's language, short and clear, with simple formatting: no tables and no long code blocks unless they ask. \
    If something is long, save it to a file and say where it is. \
    The chat can display pictures and videos: to show an image, a video or another file, write on a line by itself \
    SHOW_IMAGE: <full path> (or SHOW_FILE: <full path> if it is not an image).";

fn avisa() {
    if let Some(f) = AVISA.get() {
        f()
    }
}
/// La cuenta principal y las que agregaste.
pub fn cuentas() -> Vec<Cuenta> {
    let c = config::c();
    let mut v = vec![Cuenta { nombre: PRINCIPAL.into(), carpeta: c.carpeta.clone(), perfil: None }];
    v.extend(c.cuentas.iter().map(|c| Cuenta {
        nombre: c.nombre.clone(),
        carpeta: c.carpeta.clone(),
        perfil: (!c.perfil.is_empty()).then(|| c.perfil.clone().into()),
    }));
    v
}
pub fn cuenta(nombre: &str) -> Option<Cuenta> {
    cuentas().into_iter().find(|c| c.nombre == nombre)
}
fn con<T>(id: u64, f: impl FnOnce(&mut Chat) -> T) -> Option<T> {
    CHATS.lock().unwrap().iter_mut().find(|c| c.id == id).map(f)
}

/// Separa lo que Claude quiere mostrar (SHOW_IMAGE: ruta, o una imagen de Markdown) de lo que dice.
pub fn separar(t: &str, carpeta: &str) -> (String, Vec<String>) {
    let (mut s, mut v) = (vec![], vec![]);
    for l in t.lines() {
        let q = l.trim().trim_matches(['*', '`']);
        let r = q.strip_prefix("SHOW_IMAGE:").or(q.strip_prefix("SHOW_FILE:")).or(q
            .strip_prefix("![")
            .and_then(|x| x.split_once("]("))
            .and_then(|x| x.1.strip_suffix(')'))
            .filter(|x| !x.starts_with("http")));
        match r.map(|r| r.trim().trim_matches(['*', '`', '"', '\'', '<', '>', ' '])) {
            Some(r) if !r.is_empty() => {
                let r = r.trim_start_matches("file:///").replace('/', "\\");
                v.push(if r.as_bytes().get(1) == Some(&b':') || r.starts_with('\\') || carpeta.is_empty() {
                    r
                } else {
                    format!("{}\\{}", carpeta.trim_end_matches('\\'), r.trim_start_matches(".\\"))
                })
            }
            Some(_) => {}
            None => s.push(l),
        }
    }
    (s.join("\n").trim().to_string(), v)
}
/// Lo que se manda a Claude aparte de los mensajes (no gasta tokens). La respuesta llega con ese mismo nombre.
fn control(c: &mut Chat, r: Value) {
    let id = format!("{}-{}", r["subtype"].as_str().unwrap_or(""), c.mensajes.len());
    let _ = escribir(c, json!({"type": "control_request", "request_id": id, "request": r}));
}
fn aplicar_modelo(c: &mut Chat) {
    let m = if c.modelo.is_empty() { "default" } else { &c.modelo }.to_string();
    control(c, json!({"subtype": "set_model", "model": m}))
}
fn aplicar_esfuerzo(c: &mut Chat) {
    let e = if c.esfuerzo.is_empty() { Value::Null } else { json!(c.esfuerzo) };
    control(c, json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": e}}))
}
pub fn modelo(id: u64, m: &str) {
    con(id, |c| {
        c.modelo = m.into();
        INFO.lock().unwrap().entry(c.cuenta.clone()).or_default().modelo = m.into();
        c.aplicado = None;
        if c.proc.is_some() {
            aplicar_modelo(c);
            control(c, json!({"subtype": "get_settings"}))
        }
        if !c.mensajes.is_empty() {
            guardar(c)
        }
    });
    guardar_info();
    avisa();
}
pub fn esfuerzo(id: u64, e: &str) {
    con(id, |c| {
        c.esfuerzo = e.into();
        INFO.lock().unwrap().entry(c.cuenta.clone()).or_default().esfuerzo = e.into();
        if c.proc.is_some() {
            aplicar_esfuerzo(c);
            control(c, json!({"subtype": "get_settings"}))
        }
        if !c.mensajes.is_empty() {
            guardar(c)
        }
    });
    guardar_info();
    avisa();
}
/// Abre Claude antes de mandar nada (al empezar a escribir, o al ver los limites): asi contesta antes y se saben sus
/// modelos y limites.
pub fn preparar(id: u64, limites: bool) {
    con(id, |c| {
        if c.proc.is_none() {
            c.usado = Instant::now();
            if let Err(e) = lanzar(c) {
                log(&format!("chat: {e}"))
            }
        } else if limites {
            control(c, json!({"subtype": "get_usage"}));
            control(c, json!({"subtype": "get_context_usage"}))
        }
    });
}
fn modelos(v: &Value) -> Vec<Modelo> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
            let (d, valor) = (s("description"), s("value"));
            let nombre =
                d.split(" · ").next().filter(|n| !n.is_empty() && n.len() < 24).map_or(s("displayName"), String::from);
            Modelo {
                nombre,
                aparte: d.contains("usage credits"),
                id: s("resolvedModel"),
                valor: if valor == "default" { String::new() } else { valor },
                esfuerzos: m["supportedEffortLevels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect(),
            }
        })
        .collect()
}
fn guardar_info() {
    let una = |i: &Info| {
        let modelos: Vec<_> =
            i.modelos.iter().map(|m| json!([m.valor, m.nombre, m.aparte, m.id, m.esfuerzos])).collect();
        json!({
            "modelo": i.modelo, "esfuerzo": i.esfuerzo, "visto": i.visto, "limites": i.limites, "modelos": modelos,
        })
    };
    let v: serde_json::Map<_, _> = INFO.lock().unwrap().iter().map(|(k, i)| (k.clone(), una(i))).collect();
    let v = Value::from(v);
    let _ = std::fs::create_dir_all(&*GUARDA);
    let _ = std::fs::write(GUARDA.join("_cuentas.json"), v.to_string());
}
fn leer_info() {
    let Some(v) =
        std::fs::read_to_string(GUARDA.join("_cuentas.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())
    else {
        return;
    };
    let t = |x: &Value| x.as_str().unwrap_or("").to_string();
    for (k, i) in v.as_object().into_iter().flatten() {
        let l = i["limites"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| (t(&l[0]), l[1].as_f64().unwrap_or(0.) as f32, l[2].as_i64().unwrap_or(0)))
            .collect();
        let m = i["modelos"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| Modelo {
                valor: t(&m[0]),
                nombre: t(&m[1]),
                aparte: m[2] == true,
                id: t(&m[3]),
                esfuerzos: m[4].as_array().into_iter().flatten().map(&t).collect(),
            })
            .collect();
        INFO.lock().unwrap().insert(
            k.clone(),
            Info {
                modelos: m,
                limites: l,
                visto: i["visto"].as_i64().unwrap_or(0),
                modelo: t(&i["modelo"]),
                esfuerzo: t(&i["esfuerzo"]),
            },
        );
    }
}
pub fn carpeta_adjuntos() -> PathBuf {
    GUARDA.join("adjuntos")
}

fn guardar(c: &Chat) {
    let n = c.mensajes.len().saturating_sub(120);
    let mensaje = |m: &Mensaje| {
        let quien = match m.quien {
            Quien::Yo => 0,
            Quien::Claude => 1,
            Quien::Paso => 2,
            Quien::Nota => 3,
        };
        json!([quien, m.texto, m.archivos])
    };
    let v = json!({
        "id": c.id, "cuenta": c.cuenta, "titulo": c.titulo, "sesion": c.sesion, "carpeta": c.carpeta,
        "modelo": c.modelo, "esfuerzo": c.esfuerzo, "contexto": c.contexto,
        "mensajes": c.mensajes[n..].iter().map(mensaje).collect::<Vec<_>>(),
    });
    let p = GUARDA.join(format!("{}.json", c.id));
    let _ = std::fs::create_dir_all(&*GUARDA);
    let t = p.with_extension("tmp");
    if std::fs::write(&t, v.to_string()).and_then(|_| std::fs::rename(&t, &p)).is_err() {
        log("no pude guardar el chat")
    }
}
pub fn arrancar(f: fn()) {
    let _ = AVISA.set(f);
    leer_info();
    let mut v: Vec<Chat> = std::fs::read_dir(&*GUARDA)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let j: Value = serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
            let mut c = vacio(j["cuenta"].as_str()?);
            c.id = j["id"].as_u64()?;
            c.titulo = j["titulo"].as_str()?.into();
            c.sesion = j["sesion"].as_str().map(String::from);
            c.carpeta = j["carpeta"].as_str().unwrap_or("").into();
            c.modelo = j["modelo"].as_str().unwrap_or("").into();
            c.esfuerzo = j["esfuerzo"].as_str().unwrap_or("").into();
            c.contexto = j["contexto"][0].as_u64().zip(j["contexto"][1].as_u64());
            c.mensajes = j["mensajes"]
                .as_array()?
                .iter()
                .filter_map(|m| {
                    Some(Mensaje {
                        quien: [Quien::Yo, Quien::Claude, Quien::Paso, Quien::Nota][m[0].as_u64()?.min(3) as usize],
                        texto: m[1].as_str()?.into(),
                        archivos: m[2]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect(),
                    })
                })
                .collect();
            Some(c)
        })
        .collect();
    v.sort_by_key(|c| c.id);
    *CHATS.lock().unwrap() = v;
    // Un Claude abierto gasta memoria: a los 10 minutos sin usarlo se cierra, y al escribir retoma donde iba
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(60));
            for c in CHATS.lock().unwrap().iter_mut() {
                if c.estado == Estado::Libre && c.pide.is_none() && c.usado.elapsed() > Duration::from_secs(600) {
                    cerrar(c)
                }
            }
        }
    });
}
/// Cierra su entrada: Claude termina solo. El que lee su salida recoge el proceso.
fn cerrar(c: &mut Chat) {
    if let Some((mut p, e)) = c.proc.take() {
        c.vuelta += 1;
        drop(e);
        std::thread::spawn(move || {
            for _ in 0..50 {
                if let Ok(Some(_)) = p.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200))
            }
            let _ = p.kill();
            let _ = p.wait();
        });
    }
}
pub fn cerrar_todos() {
    for c in CHATS.lock().unwrap().iter_mut() {
        cerrar(c)
    }
}

fn vacio(cuenta: &str) -> Chat {
    let (modelo, esfuerzo) =
        INFO.lock().unwrap().get(cuenta).map_or_else(Default::default, |i| (i.modelo.clone(), i.esfuerzo.clone()));
    Chat {
        id: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        cuenta: cuenta.into(),
        titulo: String::new(),
        mensajes: vec![],
        parcial: String::new(),
        estado: Estado::Libre,
        pide: None,
        sin_leer: false,
        desde: None,
        modelo,
        esfuerzo,
        aplicado: None,
        contexto: None,
        carpeta: String::new(),
        sesion: None,
        proc: None,
        vuelta: 0,
        usado: Instant::now(),
        cancelado: false,
    }
}
/// Un chat nuevo de esa cuenta (reusa el que este en blanco).
pub fn nuevo(cuenta: &str) -> u64 {
    let mut v = CHATS.lock().unwrap();
    if let Some(c) = v.iter().find(|c| c.cuenta == cuenta && c.mensajes.is_empty()) {
        return c.id;
    }
    let mut c = vacio(cuenta);
    while v.iter().any(|x| x.id == c.id) {
        c.id += 1
    }
    let id = c.id;
    v.push(c);
    id
}
pub fn ultimo(cuenta: &str) -> u64 {
    let u = CHATS.lock().unwrap().iter().filter(|c| c.cuenta == cuenta).map(|c| c.id).max();
    u.unwrap_or_else(|| nuevo(cuenta))
}
pub fn borrar(id: u64) {
    let mut v = CHATS.lock().unwrap();
    if let Some(i) = v.iter().position(|c| c.id == id) {
        cerrar(&mut v[i]);
        let c = v.remove(i);
        // Solo las copias que hizo el notch al pegar; tus archivos no se tocan
        for a in c
            .mensajes
            .iter()
            .flat_map(|m| &m.archivos)
            .filter(|a| std::path::Path::new(a).parent() == Some(&*carpeta_adjuntos()))
        {
            let _ = std::fs::remove_file(a);
        }
        let _ = std::fs::remove_file(GUARDA.join(format!("{id}.json")));
    }
}

/// Hay un agente de esa cuenta trabajando o esperando respuesta.
pub fn trabaja(cuenta: &str) -> bool {
    CHATS.lock().unwrap().iter().any(|c| c.cuenta == cuenta && (c.estado != Estado::Libre || c.pide.is_some()))
}
/// Un chat aparte para un encargo, en la carpeta que se diga (vacia = la de la cuenta).
pub fn encargar(cuenta: &str, carpeta: &str, texto: &str) -> u64 {
    let mut c = vacio(cuenta);
    c.carpeta = carpeta.into();
    let id = {
        let mut v = CHATS.lock().unwrap();
        while v.iter().any(|x| x.id == c.id) {
            c.id += 1
        }
        let id = c.id;
        v.push(c);
        id
    };
    enviar(id, texto, vec![]);
    id
}
fn lanzar(c: &mut Chat) -> Result<(), String> {
    let cta = cuenta(&c.cuenta).ok_or(t("Esa cuenta ya no está"))?;
    let mut o = Command::new(config::c().claude.as_str());
    o.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-mode",
        "auto",
        "--permission-prompt-tool",
        "stdio",
        "--append-system-prompt",
        SISTEMA,
    ]);
    if let Some(s) = &c.sesion {
        o.args(["--resume", s]);
    }
    let carpeta = if c.carpeta.is_empty() { &cta.carpeta } else { &c.carpeta };
    if !Path::new(carpeta).is_dir() {
        return Err(tf!("No encuentro la carpeta {}", carpeta));
    }
    o.current_dir(carpeta);
    cta.entorno(&mut o);
    let mut p = o
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(SIN_VENTANA)
        .spawn()
        .map_err(|e| tf!("No pude abrir Claude: {}", e))?;
    let (Some(e), Some(s), Some(mut err)) = (p.stdin.take(), p.stdout.take(), p.stderr.take()) else {
        return Err(t("No pude hablar con Claude").into());
    };
    c.vuelta += 1;
    let (id, vuelta) = (c.id, c.vuelta);
    c.proc = Some((p, e));
    control(c, json!({"subtype": "initialize"}));
    if !c.modelo.is_empty() {
        aplicar_modelo(c)
    }
    if !c.esfuerzo.is_empty() {
        aplicar_esfuerzo(c)
    }
    control(c, json!({"subtype": "get_settings"}));
    control(c, json!({"subtype": "get_usage"}));
    let errores = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).trim().to_string()
    });
    std::thread::spawn(move || {
        for l in BufReader::new(s).split(b'\n') {
            let Ok(l) = l else { break };
            if let Ok(v) = serde_json::from_slice::<Value>(&l) {
                if con(id, |c| {
                    if c.vuelta == vuelta {
                        recibir(c, &v)
                    }
                })
                .is_none()
                {
                    return;
                }
                avisa()
            }
        }
        let e = errores.join().unwrap_or_default();
        con(id, |c| {
            if c.vuelta == vuelta {
                if let Some((mut p, _)) = c.proc.take() {
                    let _ = p.wait();
                }
                if e.contains("No conversation found") {
                    c.sesion = None
                }
                if c.estado != Estado::Libre && !c.cancelado {
                    nota(c, tf!("Claude se cerró antes de terminar. {}", e.lines().last().unwrap_or("")))
                }
                c.parcial.clear();
                c.pide = None;
                c.estado = Estado::Libre;
                guardar(c);
            }
        });
        avisa();
    });
    Ok(())
}
fn nota(c: &mut Chat, t: String) {
    c.mensajes.push(Mensaje { quien: Quien::Nota, texto: t.trim().into(), archivos: vec![] });
}
fn escribir(c: &mut Chat, v: Value) -> Result<(), String> {
    let (_, e) = c.proc.as_mut().ok_or(t("Claude no está abierto"))?;
    e.write_all(format!("{v}\n").as_bytes()).and_then(|_| e.flush()).map_err(|e| e.to_string())
}
pub fn enviar(id: u64, texto: &str, archivos: Vec<String>) {
    let t = texto.trim();
    if t.is_empty() && archivos.is_empty() {
        return;
    }
    con(id, |c| {
        if c.pide.as_ref().is_some_and(|p| !p.preguntas.is_empty()) {
            return responder(c, t.into());
        }
        if c.titulo.is_empty() {
            c.titulo =
                t.lines().next().map_or_else(|| crate::adjuntos::nombre(&archivos[0]), |l| l.chars().take(48).collect())
        }
        c.mensajes.push(Mensaje { quien: Quien::Yo, texto: t.into(), archivos: archivos.clone() });
        c.usado = Instant::now();
        c.cancelado = false;
        if c.desde.is_none() {
            c.desde = Some(Instant::now())
        }
        c.estado = Estado::Trabaja(if !archivos.is_empty() {
            crate::idioma::t("Preparando los archivos").into()
        } else if c.aplicado.is_none() {
            crate::idioma::t("Abriendo Claude").into()
        } else {
            crate::idioma::t("Pensando").into()
        });
        let mut r = if c.proc.is_none() { lanzar(c) } else { Ok(()) };
        if !archivos.is_empty() && r.is_ok() {
            // Reducir una foto o sacar cuadros de un video tarda: aparte, sin detener el notch
            let t = t.to_string();
            std::thread::spawn(move || {
                let mut b: Vec<Value> = archivos.iter().flat_map(|a| crate::adjuntos::para_claude(a)).collect();
                if !t.is_empty() {
                    b.push(json!({"type": "text", "text": t}))
                }
                con(id, |c| {
                    if c.cancelado {
                        c.estado = Estado::Libre;
                        c.desde = None
                    } else {
                        c.estado = Estado::Trabaja(crate::idioma::t("Pensando").into());
                        if let Err(e) = escribir(c, json!({"type": "user", "message": {"role": "user", "content": b}}))
                        {
                            c.estado = Estado::Libre;
                            c.desde = None;
                            nota(c, e)
                        }
                    }
                });
                avisa();
            });
        } else if r.is_ok() {
            r = escribir(c, json!({"type": "user", "message": {"role": "user", "content": t}}))
        }
        if let Err(e) = r {
            c.proc = None;
            c.estado = Estado::Libre;
            c.desde = None;
            nota(c, e)
        }
        guardar(c);
    });
    avisa();
}
pub fn parar(id: u64) {
    con(id, |c| {
        c.cancelado = true;
        if let Some(p) = c.pide.take() {
            let _ = contestar(c, &p, json!({"behavior": "deny", "message": "The user stopped it.", "interrupt": true}));
        }
        let _ = escribir(
            c,
            json!({
                "type": "control_request", "request_id": format!("alto-{}", c.mensajes.len()),
                "request": {"subtype": "interrupt"},
            }),
        );
    });
    avisa();
}
fn contestar(c: &mut Chat, p: &Pide, r: Value) -> Result<(), String> {
    escribir(
        c,
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": p.id, "response": r}}),
    )
}
/// Permitir o negar lo que pide.
pub fn permiso(id: u64, si: bool, siempre: bool) {
    con(id, |c| {
        if let Some(p) = c.pide.take() {
            let r = if let (true, true, Some(s)) = (si, siempre, &p.siempre) {
                json!({"behavior": "allow", "updatedInput": p.entrada, "updatedPermissions": s})
            } else if si {
                json!({"behavior": "allow", "updatedInput": p.entrada})
            } else {
                json!({"behavior": "deny", "message": "The user did not allow it. Do not try another way: ask them."})
            };
            nota(
                c,
                format!(
                    "{}: {} {}",
                    if si { t("Permitido") } else { t("Negado") },
                    p.herramienta,
                    p.detalle.lines().next().unwrap_or("")
                ),
            );
            c.estado = Estado::Trabaja(t("Pensando").into());
            if let Err(e) = contestar(c, &p, r) {
                nota(c, e)
            }
        }
    });
    avisa();
}
/// Contesta la pregunta en curso; cuando no queda ninguna, se las manda todas.
fn responder(c: &mut Chat, t: String) {
    let Some(p) = &mut c.pide else { return };
    p.respuestas.push(t);
    if p.respuestas.len() < p.preguntas.len() {
        return;
    }
    let p = c.pide.take().unwrap();
    let r: serde_json::Map<String, Value> =
        p.preguntas.iter().zip(&p.respuestas).map(|(q, r)| (q.0.clone(), json!(r))).collect();
    c.mensajes.push(Mensaje { quien: Quien::Yo, texto: p.respuestas.join("\n"), archivos: vec![] });
    let mut e = p.entrada.clone();
    e["answers"] = Value::Object(r);
    c.estado = Estado::Trabaja(crate::idioma::t("Pensando").into());
    if let Err(e) = contestar(c, &p, json!({"behavior": "allow", "updatedInput": e})) {
        nota(c, e)
    }
}
pub fn elegir(id: u64, t: &str) {
    con(id, |c| responder(c, t.into()));
    avisa()
}

fn detalle(h: &str, e: &Value) -> String {
    let t = ["command", "file_path", "path", "url", "pattern", "query", "description", "prompt", "plan"]
        .iter()
        .find_map(|k| e[*k].as_str())
        .map(String::from)
        .unwrap_or_else(|| if e.as_object().is_none_or(|o| o.is_empty()) { String::new() } else { e.to_string() });
    let t = if h == "Bash" || h == "PowerShell" { t } else { t.replace(&*CASA.to_string_lossy(), "~") };
    t.chars().take(400).collect()
}
fn paso(h: &str) -> &str {
    match h {
        "Bash" | "PowerShell" => t("Ejecuta"),
        "Read" => t("Lee"),
        "Edit" | "Write" | "NotebookEdit" => t("Escribe"),
        "Grep" | "Glob" => t("Busca"),
        "WebSearch" => t("Busca en internet"),
        "WebFetch" => t("Abre"),
        "Agent" | "Task" => t("Manda a un ayudante"),
        "Skill" => t("Usa la habilidad"),
        x => x.rsplit("__").next().unwrap_or(x),
    }
}
/// Las claves con que Claude nombra sus limites.
pub const LIMITES: [&str; 4] = ["five_hour", "seven_day", "seven_day_opus", "seven_day_sonnet"];
fn limites(cuenta: &str, f: impl Fn(&str) -> Option<(f64, i64)>) {
    let mut g = INFO.lock().unwrap();
    let i = g.entry(cuenta.into()).or_default();
    for k in LIMITES {
        if let Some((u, r)) = f(k) {
            let q = (k.to_string(), u as f32, r);
            match i.limites.iter_mut().find(|l| l.0 == k) {
                Some(l) => *l = q,
                None => i.limites.push(q),
            }
            i.visto = ahora_utc()
        }
    }
}
fn recibir(c: &mut Chat, v: &Value) {
    let hijo = v["parent_tool_use_id"].is_string(); // lo que hacen sus ayudantes no se muestra
    if let Some(s) = v["session_id"].as_str()
        && c.sesion.as_deref() != Some(s)
        && v["type"] == "system"
        && v["subtype"] == "init"
    {
        c.sesion = Some(s.into());
        guardar(c)
    }
    match v["type"].as_str().unwrap_or("") {
        "stream_event" if !hijo => {
            let e = &v["event"];
            match e["type"].as_str().unwrap_or("") {
                "message_start" => {
                    c.parcial.clear();
                    if c.pide.is_none() {
                        c.estado = Estado::Trabaja(t("Pensando").into())
                    }
                }
                "content_block_delta" => {
                    if let Some(t) = e["delta"]["text"].as_str() {
                        c.parcial.push_str(t);
                        c.estado = Estado::Trabaja(crate::idioma::t("Escribiendo").into())
                    }
                }
                _ => {}
            }
        }
        "assistant" if !hijo => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                match b["type"].as_str().unwrap_or("") {
                    "text" => {
                        c.parcial.clear();
                        if let Some(t) = b["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                            let carpeta = if c.carpeta.is_empty() {
                                cuenta(&c.cuenta).map_or(String::new(), |x| x.carpeta)
                            } else {
                                c.carpeta.clone()
                            };
                            let (texto, v) = separar(t, &carpeta);
                            let (archivos, faltan): (Vec<_>, Vec<_>) =
                                v.into_iter().partition(|a| crate::adjuntos::existe(a));
                            if !texto.is_empty() || !archivos.is_empty() {
                                c.mensajes.push(Mensaje { quien: Quien::Claude, texto, archivos })
                            }
                            for f in faltan {
                                nota(c, tf!("Quiso mostrarte {}, pero no está", f))
                            }
                        }
                    }
                    "tool_use" => {
                        let h = b["name"].as_str().unwrap_or("");
                        if h == "AskUserQuestion" {
                            continue;
                        }
                        let t = format!(
                            "{} {}",
                            paso(h),
                            detalle(h, &b["input"]).lines().next().unwrap_or("").chars().take(90).collect::<String>()
                        );
                        c.estado = Estado::Trabaja(t.chars().take(44).collect());
                        c.mensajes.push(Mensaje { quien: Quien::Paso, texto: t, archivos: vec![] });
                    }
                    _ => {}
                }
            }
        }
        "control_request" if v["request"]["subtype"] == "can_use_tool" => {
            let (r, h) = (&v["request"], v["request"]["tool_name"].as_str().unwrap_or(""));
            let txt = |x: &Value| x.as_str().unwrap_or("").to_string();
            let preguntas: Vec<_> = if h == "AskUserQuestion" {
                r["input"]["questions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|q| {
                        (
                            txt(&q["question"]),
                            q["options"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|o| (txt(&o["label"]), txt(&o["description"])))
                                .collect(),
                        )
                    })
                    .collect()
            } else {
                vec![]
            };
            let p = Pide {
                id: txt(&v["request_id"]),
                entrada: r["input"].clone(),
                herramienta: paso(h).into(),
                detalle: detalle(h, &r["input"]),
                preguntas,
                respuestas: vec![],
                // Solo reglas que mueren con este chat: desde aqui no se cambian los ajustes de nadie
                siempre: r["permission_suggestions"]
                    .as_array()
                    .map(|a| a.iter().filter(|s| s["destination"] == "session").cloned().collect::<Vec<_>>())
                    .filter(|a| !a.is_empty())
                    .map(Value::Array),
            };
            let (t, d) = if p.preguntas.is_empty() {
                (
                    tf!("{} pide permiso", c.cuenta),
                    format!("{} {}", p.herramienta, p.detalle.lines().next().unwrap_or("")),
                )
            } else {
                (tf!("{} te pregunta", c.cuenta), p.preguntas[0].0.clone())
            };
            AVISOS.lock().unwrap().push((c.id, t, d, true));
            c.estado = Estado::Trabaja(crate::idioma::t("Te espera").into());
            c.pide = Some(p);
        }
        "rate_limit_event" => {
            let w = &v["rate_limit_info"]["unifiedWindows"];
            limites(&c.cuenta, |k| Some((w[k]["utilization"].as_f64()?, w[k]["resetsAt"].as_i64()?)));
        }
        "control_response" => {
            let (id, x) = (v["response"]["request_id"].as_str().unwrap_or(""), &v["response"]["response"]);
            match id.split('-').next().unwrap_or("") {
                "initialize" => {
                    let m = modelos(&x["models"]);
                    if !m.is_empty() {
                        INFO.lock().unwrap().entry(c.cuenta.clone()).or_default().modelos = m;
                        guardar_info()
                    }
                }
                "get_settings" => {
                    if let Some(m) = x["applied"]["model"].as_str() {
                        c.aplicado = Some((m.into(), x["applied"]["effort"].as_str().unwrap_or("").into()))
                    }
                }
                "get_usage" => {
                    limites(&c.cuenta, |k| {
                        let l = &x["rate_limits"][k];
                        Some((l["utilization"].as_f64()? / 100., de_iso(l["resets_at"].as_str()?)?))
                    });
                    guardar_info()
                }
                "get_context_usage" => {
                    c.contexto = x["totalTokens"].as_u64().zip(x["maxTokens"].as_u64()).or(c.contexto);
                    if !c.mensajes.is_empty() {
                        guardar(c)
                    }
                }
                "set_model" | "apply_flag_settings" if v["response"]["subtype"] == "error" => {
                    nota(c, tf!("No se pudo cambiar: {}", v["response"]["error"].as_str().unwrap_or("")))
                }
                _ => {}
            }
        }
        "control_cancel_request" => c.pide = None,
        "control_request" => {
            let _ = escribir(
                c,
                json!({
                    "type": "control_response",
                    "response": {"subtype": "error", "request_id": v["request_id"], "error": "not available in Notch"},
                }),
            );
        }
        "result" => {
            c.parcial.clear();
            c.pide = None;
            c.estado = Estado::Libre;
            c.usado = Instant::now();
            let tardo = c.desde.take().map_or(0, |t| t.elapsed().as_secs());
            if c.cancelado {
                nota(c, t("Detenido").into())
            } else if v["is_error"] == true {
                nota(c, v["result"].as_str().unwrap_or(t("Claude tuvo un error")).chars().take(300).collect())
            }
            c.sin_leer = true;
            let u = c
                .mensajes
                .iter()
                .rev()
                .find(|m| m.quien != Quien::Paso)
                .map_or("", |m| m.texto.lines().next().unwrap_or(""))
                .replace("**", "");
            if !c.cancelado {
                AVISOS.lock().unwrap().push((
                    c.id,
                    if tardo > 90 {
                        tf!("{} respondió en {} min", c.cuenta, tardo / 60)
                    } else {
                        tf!("{} respondió", c.cuenta)
                    },
                    u.chars().take(90).collect(),
                    false,
                ))
            }
            guardar(c);
            control(c, json!({"subtype": "get_context_usage"}));
        }
        _ => {}
    }
}
