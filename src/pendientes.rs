//! Pendientes: notas de cosas por hacer. Cada una se puede asignar a un agente (un chat nuevo) en el proyecto que
//! elijas.
use crate::chat::{self, Estado, Quien};
use crate::config::DIR;
use crate::idioma::t;
use crate::util::log;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, PartialEq, Debug)]
pub struct Pendiente {
    pub id: u64,
    pub texto: String,
    pub hecho: bool,
    pub chat: u64,
    pub donde: String,
}
/// Un sitio donde puede trabajar un agente. `carpeta` vacia = la de esa cuenta.
#[derive(Clone, PartialEq, Debug)]
pub struct Destino {
    pub cuenta: String,
    pub carpeta: String,
    pub nombre: String,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Va {
    Libre,
    Trabaja(String, i64),
    Pide,
    Listo,
    Cortado,
}

pub static LISTA: Mutex<Vec<Pendiente>> = Mutex::new(vec![]);
static ARCHIVO: LazyLock<PathBuf> = LazyLock::new(|| DIR.join("tasks.json"));

pub fn arrancar() {
    let Ok(s) = std::fs::read_to_string(&*ARCHIVO) else { return };
    match serde_json::from_str::<Value>(&s) {
        Ok(j) => {
            *LISTA.lock().unwrap() = j
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| {
                    Some(Pendiente {
                        id: x["id"].as_u64()?,
                        texto: x["texto"].as_str()?.into(),
                        hecho: x["hecho"] == true,
                        chat: x["chat"].as_u64().unwrap_or(0),
                        donde: x["donde"].as_str().unwrap_or("").into(),
                    })
                })
                .collect()
        }
        // Nunca se pisa una lista que no se pudo leer
        Err(e) => {
            log(&format!("pendientes: {e}"));
            let _ = std::fs::rename(&*ARCHIVO, ARCHIVO.with_extension("bad.json"));
        }
    }
}
fn cambiar<T>(f: impl FnOnce(&mut Vec<Pendiente>) -> T) -> T {
    let mut v = LISTA.lock().unwrap();
    let r = f(&mut v);
    let j: Vec<Value> = v
        .iter()
        .map(|p| json!({"id": p.id, "texto": p.texto, "hecho": p.hecho, "chat": p.chat, "donde": p.donde}))
        .collect();
    let t = ARCHIVO.with_extension("tmp");
    if std::fs::write(&t, Value::from(j).to_string()).and_then(|_| std::fs::rename(&t, &*ARCHIVO)).is_err() {
        log("no pude guardar los pendientes")
    }
    r
}
/// Uno nuevo (arriba), o el texto cambiado de uno que ya estaba.
pub fn anotar(texto: &str, id: Option<u64>) {
    let texto = texto.trim().to_string();
    if texto.is_empty() {
        return;
    }
    cambiar(|v| match v.iter_mut().find(|p| Some(p.id) == id) {
        Some(p) => p.texto = texto,
        None => {
            let mut n = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            while v.iter().any(|p| p.id == n) {
                n += 1
            }
            v.insert(0, Pendiente { id: n, texto, hecho: false, chat: 0, donde: String::new() })
        }
    })
}
pub fn hecho(id: u64) {
    cambiar(|v| {
        if let Some(p) = v.iter_mut().find(|p| p.id == id) {
            p.hecho = !p.hecho
        }
    })
}
pub fn borrar(id: u64) {
    cambiar(|v| v.retain(|p| p.id != id))
}
pub fn borrar_hechos() {
    cambiar(|v| v.retain(|p| !p.hecho))
}
/// Le da el pendiente a un agente. Devuelve su chat.
pub fn asignar(id: u64, d: &Destino) -> Option<u64> {
    let t = LISTA.lock().unwrap().iter().find(|p| p.id == id)?.texto.clone();
    let c = chat::encargar(&d.cuenta, &d.carpeta, &t);
    cambiar(|v| {
        if let Some(p) = v.iter_mut().find(|p| p.id == id) {
            p.chat = c;
            p.donde = d.nombre.clone()
        }
    });
    Some(c)
}
/// Como va el agente que lo tiene.
pub fn va(p: &Pendiente, chats: &[chat::Chat]) -> Va {
    let Some(c) = chats.iter().find(|c| c.id == p.chat) else { return Va::Libre };
    if c.pide.is_some() {
        return Va::Pide;
    }
    if let Estado::Trabaja(t) = &c.estado {
        return Va::Trabaja(t.clone(), c.desde.map_or(0, |d| d.elapsed().as_secs() as i64));
    }
    if c.mensajes.last().is_some_and(|m| m.quien == Quien::Claude) { Va::Listo } else { Va::Cortado }
}
/// La carpeta de cada cuenta agregada (siempre con esa cuenta) y las demas de tu carpeta de proyectos (con la
/// principal).
pub fn destinos() -> Vec<Destino> {
    let c = chat::cuentas();
    let ultimo = |p: &str| Path::new(p).file_name().map_or(p.to_string(), |n| n.to_string_lossy().into_owned());
    let mut v: Vec<Destino> = c
        .iter()
        .skip(1)
        .map(|c| Destino { cuenta: c.nombre.clone(), carpeta: String::new(), nombre: ultimo(&c.carpeta) })
        .collect();
    // Sin carpeta de proyectos elegida seria la del usuario entero: Descargas, Fotos... eso no son proyectos
    let raiz = c[0].carpeta.clone();
    let elegida = Path::new(&raiz) != crate::config::CASA.as_path();
    let mut s: Vec<Destino> = std::fs::read_dir(raiz)
        .ok()
        .filter(|_| elegida)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let (n, p) = (e.file_name().to_string_lossy().into_owned(), e.path().to_string_lossy().into_owned());
            let de_otra = c.iter().skip(1).any(|c| {
                let (a, b) = (c.carpeta.to_lowercase(), p.to_lowercase());
                a == b || a.starts_with(&format!("{b}\\"))
            });
            (!n.starts_with(['_', '.']) && !de_otra).then_some(Destino {
                cuenta: c[0].nombre.clone(),
                carpeta: p,
                nombre: n,
            })
        })
        .collect();
    s.sort_by_key(|d| d.nombre.to_lowercase());
    v.extend(s);
    v.push(Destino { cuenta: c[0].nombre.clone(), carpeta: String::new(), nombre: t("Otra cosa (en general)").into() });
    v
}
