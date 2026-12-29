//! Lo que usan todos los demás: el registro, abrir cosas de Windows y lanzar programas sin ventana.
use crate::config::{DIR, PRUEBA};
use crate::idioma::tf;
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

/// CREATE_NO_WINDOW: el programa corre sin abrir una consola.
pub const SIN_VENTANA: u32 = 0x0800_0000;
/// Hay un juego o video a pantalla completa: no se pide nada hasta que termine.
pub static OCUPADO: AtomicBool = AtomicBool::new(false);
/// El juego o video está en el mismo monitor que el notch: no se ve, así que nada tiene que trabajar.
pub static ESCONDIDO: AtomicBool = AtomicBool::new(false);

/// Agrega una línea a `notch.log`. Si crece mucho, empieza de nuevo y deja el anterior como `notch.old.log`.
pub fn log(t: &str) {
    let p = DIR.join("notch.log");
    if fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = fs::rename(&p, DIR.join("notch.old.log"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{}  {t}", crate::tiempo::ahora());
    }
}

/// Abre un archivo, una carpeta o una dirección con lo que Windows use para eso.
pub fn abrir(que: &str) -> Result<(), String> {
    if *PRUEBA {
        log(&format!("abrir {que}"));
        return Ok(());
    }
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    use windows::core::{HSTRING, w};
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(que), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(tf!("No se pudo abrir {}", que)) }
}

/// Corre un programa sin ventana y espera. Devuelve lo que escribió, o su error.
pub fn correr(c: &mut Command) -> Result<String, String> {
    let r = c.stdin(Stdio::null()).creation_flags(SIN_VENTANA).output().map_err(|e| e.to_string())?;
    let limpio = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    let (salida, error) = (limpio(&r.stdout), limpio(&r.stderr));
    if r.status.success() { Ok(salida) } else { Err(if error.is_empty() { salida } else { error }) }
}

/// El `ssh` de Windows con lo necesario para no quedarse esperando: sin contraseñas y con límites de tiempo.
pub fn ssh(host: &str) -> Command {
    let mut c = Command::new(r"C:\Windows\System32\OpenSSH\ssh.exe");
    for o in ["BatchMode=yes", "ConnectTimeout=6", "ServerAliveInterval=5", "ServerAliveCountMax=3"] {
        c.args(["-o", o]);
    }
    c.args(["--", host]);
    c
}
