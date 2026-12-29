//! Agregar y quitar cuentas de Claude. La lista está en `config.json`; cada una tiene su propia carpeta de perfil.
//! La sesión se inicia en el navegador: aquí no se ve ni se guarda ninguna contraseña.
use crate::chat::{self, PRINCIPAL};
use crate::config::{self, CASA, DIR, PRUEBA};
use crate::idioma::{t, tf};
use crate::util::SIN_VENTANA;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub enum Sesion {
    Dentro(String),
    Fuera,
    Entrando,
    Mal(String),
}
pub static SESIONES: Mutex<BTreeMap<String, Sesion>> = Mutex::new(BTreeMap::new());
/// La carpeta elegida para la cuenta nueva.
pub static CARPETA: Mutex<String> = Mutex::new(String::new());
static VIENDO: AtomicBool = AtomicBool::new(false);

fn claude(c: &chat::Cuenta, args: &[&str]) -> Command {
    let mut o = Command::new(config::c().claude.as_str());
    o.args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(SIN_VENTANA);
    c.entorno(&mut o);
    o
}
fn sesion(c: &chat::Cuenta) -> Sesion {
    let Ok(r) = claude(c, &["auth", "status", "--json"]).output() else {
        return Sesion::Mal(t("No pude abrir Claude").into());
    };
    let j: Value = serde_json::from_slice(&r.stdout).unwrap_or_default();
    if j["loggedIn"] != true {
        return Sesion::Fuera;
    }
    let plan = match j["subscriptionType"].as_str().unwrap_or("") {
        "pro" => "Pro",
        "max" => "Max",
        "team" => "Team",
        "enterprise" => "Enterprise",
        _ => "",
    };
    let correo = j["email"].as_str().unwrap_or(t("sesión iniciada"));
    Sesion::Dentro([correo, plan].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
}
/// Pregunta a cada cuenta si tiene sesión, una por una.
pub fn revisar(avisa: fn()) {
    if VIENDO.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        for c in chat::cuentas() {
            if SESIONES.lock().unwrap().get(&c.nombre) == Some(&Sesion::Entrando) {
                continue;
            }
            let s = sesion(&c);
            SESIONES.lock().unwrap().insert(c.nombre, s);
            avisa();
        }
        VIENDO.store(false, Relaxed);
    });
}
/// Abre el navegador para que entres con esa cuenta, y espera hasta 5 minutos.
pub fn entrar(nombre: &str) -> Result<String, String> {
    let c = chat::cuenta(nombre).ok_or(t("Esa cuenta ya no está"))?;
    if SESIONES.lock().unwrap().insert(nombre.into(), Sesion::Entrando) == Some(Sesion::Entrando) {
        return Ok(String::new());
    }
    let s = match esperar_entrada(&c) {
        Ok(()) => sesion(&c),
        Err(e) => Sesion::Mal(e),
    };
    SESIONES.lock().unwrap().insert(nombre.into(), s.clone());
    match s {
        Sesion::Dentro(_) => Ok(tf!("{}: sesión iniciada", nombre)),
        _ => Err(tf!("No se completó el inicio de sesión de {}", nombre)),
    }
}
fn esperar_entrada(c: &chat::Cuenta) -> Result<(), String> {
    let mut p = claude(c, &["auth", "login"]).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let t = Instant::now();
    while p.try_wait().map_err(|e| e.to_string())?.is_none() {
        if t.elapsed() > Duration::from_secs(300) {
            let _ = p.kill();
            let _ = p.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    Ok(())
}

/// Nombre de carpeta para el perfil: sin acentos ni espacios.
fn corto(n: &str) -> String {
    let letra = |c: char| match c {
        'á' | 'à' | 'ã' | 'â' => Some('a'),
        'é' | 'ê' => Some('e'),
        'í' => Some('i'),
        'ó' | 'ô' | 'õ' => Some('o'),
        'ú' | 'ü' => Some('u'),
        'ñ' => Some('n'),
        'ç' => Some('c'),
        ' ' | '-' | '_' => Some('-'),
        c if c.is_ascii_alphanumeric() => Some(c),
        _ => None,
    };
    n.to_lowercase().chars().filter_map(letra).collect::<String>().trim_matches('-').into()
}
pub fn agregar(nombre: &str, carpeta: &str) -> Result<String, String> {
    let n = nombre.trim();
    if n.is_empty() || n.chars().count() > 24 || !n.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) {
        return Err(t("Ponle un nombre corto, solo con letras y números").into());
    }
    if !Path::new(carpeta).is_dir() {
        return Err(t("Elige la carpeta de su proyecto").into());
    }
    // Un nombre sin letras latinas también vale: su carpeta lleva un número
    let slug = Some(corto(n)).filter(|s| !s.is_empty()).unwrap_or_else(|| crate::tiempo::ahora_utc().to_string());
    let perfil = if *PRUEBA { DIR.join("perfiles").join(&slug) } else { CASA.join(format!(".claude-{slug}")) };
    let iguales = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let ya = iguales(n, PRINCIPAL)
        || config::c().cuentas.iter().any(|c| iguales(&c.nombre, n) || iguales(&c.perfil, &perfil.to_string_lossy()));
    if ya {
        return Err(tf!("Ya hay una cuenta llamada {}", n));
    }
    std::fs::create_dir_all(&perfil).map_err(|e| e.to_string())?;
    let nueva = json!({"name": n, "folder": carpeta, "profile": perfil.to_string_lossy()});
    config::cambiar(|j| match j["accounts"].as_array_mut() {
        Some(v) => v.push(nueva),
        None => j["accounts"] = json!([nueva]),
    })?;
    SESIONES.lock().unwrap().insert(n.into(), chat::cuenta(n).as_ref().map_or(Sesion::Fuera, sesion));
    CARPETA.lock().unwrap().clear();
    Ok(tf!("Cuenta {} agregada", n))
}
/// La saca de la lista. Su perfil, su sesión y sus chats se quedan: si la agregas otra vez, vuelven.
pub fn quitar(nombre: &str) -> Result<String, String> {
    if chat::trabaja(nombre) {
        return Err(tf!("{} tiene un agente trabajando. Espera a que termine", nombre));
    }
    config::cambiar(|j| {
        if let Some(v) = j["accounts"].as_array_mut() {
            v.retain(|c| c["name"] != nombre)
        }
    })?;
    SESIONES.lock().unwrap().remove(nombre);
    Ok(tf!("Cuenta {} quitada", nombre))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn perfiles() {
        assert_eq!(super::corto("José Peña_2"), "jose-pena-2");
        assert_eq!(super::corto("¡!"), "");
    }
}
