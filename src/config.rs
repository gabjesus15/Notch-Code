//! Lo que cada persona elige: `config.json`, en `%APPDATA%\Notch`. Sin ese archivo todo funciona con lo de fábrica.
//! Las claves van en inglés porque son parte de lo público (ver `docs/configuration.md`).
//! Se vuelve a leer solo cuando cambia: no hace falta reiniciar.
use crate::idioma::{self, tf};
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::SystemTime;

/// Donde vive todo lo del notch. `NOTCH_DIR` la cambia y además enciende el modo de prueba.
pub static DIR: LazyLock<PathBuf> = LazyLock::new(|| match std::env::var("NOTCH_DIR") {
    Ok(d) => d.into(),
    Err(_) => {
        let d = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Notch");
        let _ = std::fs::create_dir_all(&d);
        d
    }
});
/// En las pruebas no se abre ni se cambia nada de verdad: solo se anota en `notch.log`.
pub static PRUEBA: LazyLock<bool> = LazyLock::new(|| std::env::var("NOTCH_DIR").is_ok());
pub static CASA: LazyLock<PathBuf> = LazyLock::new(|| std::env::var("USERPROFILE").unwrap_or_default().into());

#[derive(Clone, Default, Deserialize, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// "auto", "en" o "es".
    #[serde(rename = "language")]
    pub idioma: String,
    /// Pestañas que no quieres ver: "music", "sound", "chat", "tasks", "projects" o "remote".
    #[serde(rename = "hidden_tabs")]
    pub ocultas: Vec<String>,
    /// Donde tienes tus proyectos: ahí trabaja la cuenta principal de Claude.
    #[serde(rename = "projects_folder")]
    pub carpeta: String,
    /// El programa de Claude Code, si no está donde se instala normalmente.
    pub claude: String,
    #[serde(rename = "accounts")]
    pub cuentas: Vec<Cuenta>,
    #[serde(rename = "projects")]
    pub proyectos: Vec<Proyecto>,
    #[serde(rename = "remote")]
    pub remoto: Option<Remoto>,
    /// Piezas con luces que quieres manejar: "motherboard", "gpu" o "mouse". Ver `docs/lights.md`.
    #[serde(rename = "lights")]
    pub luces: Vec<String>,
}
/// Otra cuenta de Claude, con su propio perfil (`CLAUDE_CONFIG_DIR`).
#[derive(Clone, Default, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Cuenta {
    #[serde(rename = "name")]
    pub nombre: String,
    #[serde(rename = "folder")]
    pub carpeta: String,
    /// Vacío = usa la misma sesión que la cuenta principal.
    #[serde(rename = "profile", default)]
    pub perfil: String,
}
/// Un servidor o programa que enciendes y apagas desde el notch.
#[derive(Clone, Default, Deserialize, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Proyecto {
    #[serde(rename = "name")]
    pub nombre: String,
    #[serde(rename = "folder")]
    pub carpeta: String,
    /// Alias de `~/.ssh/config`. Vacío = corre en esta PC.
    pub ssh: String,
    /// Servicio de systemd en ese equipo: con esto no hace falta nada de lo que sigue.
    #[serde(rename = "service")]
    pub servicio: String,
    #[serde(rename = "start")]
    pub subir: String,
    #[serde(rename = "stop")]
    pub bajar: String,
    /// Comando que termina bien (código 0) si está corriendo.
    #[serde(rename = "check")]
    pub revisar: String,
    #[serde(rename = "open")]
    pub abrir: String,
    /// En esta PC, la ruta del registro; por SSH, el comando que lo muestra.
    #[serde(rename = "log")]
    pub registro: String,
}
/// La otra PC: archivos, portapapeles y pantalla. Ver `docs/remote.md`.
#[derive(Clone, Default, Deserialize, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Remoto {
    /// Alias de `~/.ssh/config`.
    pub ssh: String,
    #[serde(rename = "name")]
    pub nombre: String,
    /// Nombre o dirección para Escritorio remoto. Vacío = sin ese botón.
    pub rdp: String,
    /// Carpeta compartida de esta PC donde deja lo que manda la otra.
    #[serde(rename = "inbox")]
    pub llegan: String,
}

static ACTUAL: LazyLock<RwLock<Arc<Config>>> = LazyLock::new(Default::default);
static VISTO: Mutex<Option<SystemTime>> = Mutex::new(None);

fn archivo() -> PathBuf {
    DIR.join("config.json")
}
pub fn c() -> Arc<Config> {
    ACTUAL.read().unwrap().clone()
}
/// Claude Code: el de la configuración, el de siempre, o el que esté en el PATH.
fn buscar_claude(dicho: &str) -> String {
    if let Ok(p) = std::env::var("NOTCH_CLAUDE") {
        return p;
    }
    if !dicho.is_empty() || *PRUEBA {
        return dicho.into();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::iter::once(CASA.join(".local").join("bin"))
        .chain(std::env::split_paths(&path))
        .flat_map(|d| [d.join("claude.exe"), d.join("claude.cmd")])
        .find(|p| p.is_file())
        .map_or(String::new(), |p| p.to_string_lossy().into_owned())
}
fn entender(s: &str) -> Result<Config, String> {
    let mut c: Config = serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    // Un alias que empieza con "-" sería una opción de ssh, no un equipo
    let malo = |h: &str| h.starts_with('-') || h.contains(char::is_whitespace);
    if c.proyectos.iter().map(|p| &p.ssh).chain(c.remoto.iter().map(|r| &r.ssh)).any(|h| malo(h)) {
        return Err("ssh: use an alias from ~/.ssh/config".into());
    }
    c.remoto = c.remoto.filter(|r| !r.ssh.is_empty());
    if c.carpeta.is_empty() {
        c.carpeta = CASA.to_string_lossy().into_owned();
    }
    c.claude = buscar_claude(&c.claude);
    Ok(c)
}
/// Lee el archivo si cambió. Con un error de escritura se queda con lo de antes y lo dice.
pub fn revisar() -> Result<bool, String> {
    let fecha = std::fs::metadata(archivo()).and_then(|m| m.modified()).ok();
    let primera = ACTUAL.read().unwrap().carpeta.is_empty();
    if !primera && std::mem::replace(&mut *VISTO.lock().unwrap(), fecha) == fecha {
        return Ok(false);
    }
    *VISTO.lock().unwrap() = fecha;
    let leido = match fecha {
        Some(_) => std::fs::read_to_string(archivo()).map_err(|e| e.to_string()).and_then(|s| entender(&s)),
        None => entender("{}"),
    };
    if let Err(e) = &leido
        && primera
    {
        *ACTUAL.write().unwrap() = Arc::new(entender("{}")?);
        idioma::elegir("auto");
        return Err(e.clone());
    }
    let nueva = leido?;
    idioma::elegir(&nueva.idioma);
    *ACTUAL.write().unwrap() = Arc::new(nueva);
    Ok(true)
}
/// Cambia una parte del archivo y deja el resto como lo escribiste. Si no se entiende, no lo toca.
pub fn cambiar(f: impl FnOnce(&mut Value)) -> Result<(), String> {
    let texto = std::fs::read_to_string(archivo()).unwrap_or_else(|_| "{}".into());
    let mal = |e: String| tf!("config.json tiene un error: {}", e);
    let mut j: Value = serde_json::from_str(texto.trim_start_matches('\u{feff}')).map_err(|e| mal(e.to_string()))?;
    f(&mut j);
    let nuevo = serde_json::to_string_pretty(&j).map_err(|e| e.to_string())? + "\n";
    entender(&nuevo).map_err(mal)?;
    escribir(&archivo(), &nuevo)?;
    revisar().map(|_| ())
}
/// Deja listo el archivo (si no existe, uno con lo básico) para abrirlo.
pub fn preparar() -> Result<PathBuf, String> {
    if !archivo().exists() {
        escribir(&archivo(), include_str!("../config.default.json"))?;
    }
    Ok(archivo())
}
/// Escribe completo o no escribe: un corte de luz a la mitad no deja un archivo roto.
pub fn escribir(p: &std::path::Path, s: &str) -> Result<(), String> {
    let t = p.with_extension("tmp");
    std::fs::write(&t, s).and_then(|_| std::fs::rename(&t, p)).map_err(|e| e.to_string())
}

/// Lo que recuerda el notch por su cuenta: monitor, lugar, pestaña, colores. No es para editarlo a mano.
pub fn ajustes() -> Value {
    let leido = std::fs::read_to_string(DIR.join("state.json")).ok().and_then(|s| serde_json::from_str(&s).ok());
    leido.filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}))
}
pub fn guardar(f: impl FnOnce(&mut Value)) {
    let mut j = ajustes();
    f(&mut j);
    let _ = escribir(&DIR.join("state.json"), &j.to_string());
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ejemplos_del_repo() {
        entender(include_str!("../config.default.json")).unwrap();
        let c = entender(include_str!("../config.example.json")).unwrap();
        assert!(!c.proyectos.is_empty() && c.remoto.is_some());
    }
    #[test]
    fn vacio_y_errores() {
        let c = entender("{}").unwrap();
        assert!(c.remoto.is_none() && c.proyectos.is_empty() && !c.carpeta.is_empty());
        assert!(entender(r#"{"lenguage": "en"}"#).is_err(), "una clave mal escrita se avisa");
        assert!(entender(r#"{"remote": {"ssh": "-oProxyCommand=calc"}}"#).is_err());
        assert!(entender(r#"{"remote": {"name": "x"}}"#).unwrap().remoto.is_none());
    }
}
