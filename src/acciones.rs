//! Todo lo que se puede pedir con un clic. Lo rápido lo atiende la ventana; lo que tarda pasa por `hacer`, en otro
//! hilo.
use crate::config::{self, PRUEBA, Proyecto};
use crate::idioma::t;
use crate::util::{abrir, log};
use crate::{adjuntos, chat, cuentas, medios, panel, pendientes, proyectos, remoto, sonido};
use std::os::windows::process::CommandExt;

#[derive(Clone, PartialEq, Debug)]
pub enum Accion {
    /// Tapa lo que hay debajo sin hacer nada.
    Nada,
    Pestana(panel::Tab),
    Abrir(String),
    // Música y sonido
    Musica(String, medios::Orden),
    Elegir(String),
    Buscar(String),
    Desliza(sonido::Canal),
    Mudo(sonido::Canal, bool),
    Salida(String),
    // Chat
    Cuenta(String),
    NuevoChat,
    Historial,
    VerChat(u64),
    BorrarChat(u64),
    Enviar,
    Parar,
    Permiso(bool, bool),
    Opcion(String),
    Copiar(usize),
    Campo,
    Menu(panel::Menu),
    Modelo(String),
    Esfuerzo(String),
    Adjuntar,
    QuitarAdjunto(usize),
    VerArchivo(String),
    AbrirAfuera(String),
    Visor(crate::visor::Que),
    VisorBarra,
    Terminal(String),
    // Cuentas
    Cuentas,
    ElegirCarpeta,
    AgregarCuenta,
    NuevaCuenta(String, String),
    QuitarCuenta(String),
    Entrar(String),
    // Pendientes
    Anotar,
    Hecho(u64),
    EditarPendiente(u64),
    BorrarPendiente(u64),
    BorrarHechos,
    Asignar(u64),
    Asigna(u64, pendientes::Destino),
    // Proyectos
    Subir(String),
    Bajar(String),
    Registro(String),
    // La otra PC
    VerRemoto(bool),
    Pantalla,
    TeclaRemota(u16, u8),
    Grande,
    MandarArchivos,
    Reenviar(u64),
    QuitarEnvio(u64),
    Portapapeles(bool),
    // Esta PC
    Tiempo(i64),
    Luz(u8),
    LuzColor(u32),
    LuzMia,
    LuzApagar(bool),
    LuzTono,
    LuzBrillo,
    Configurar,
    Inicio(bool),
    Salir,
}
impl Accion {
    /// Lo que no se deshace fácil: el primer clic pregunta y el segundo lo hace.
    pub fn pide_confirmar(&self) -> bool {
        use Accion::*;
        matches!(self, Bajar(_) | Salir | BorrarChat(_) | BorrarPendiente(_) | BorrarHechos | QuitarCuenta(_))
    }
}

/// Hace lo pedido y devuelve el aviso que se muestra en el notch ("" = nada que decir).
pub fn hacer(a: Accion) -> Result<String, String> {
    let callado = |r: Result<(), String>| r.map(|_| String::new());
    let proyecto = |n: &str| -> Result<Proyecto, String> {
        config::c().proyectos.iter().find(|p| p.nombre == n).cloned().ok_or(t("Ese proyecto ya no está").into())
    };
    match a {
        Accion::Abrir(x) => callado(abrir(&x)),
        Accion::VerArchivo(x) | Accion::AbrirAfuera(x) => callado(adjuntos::ver(&x)),
        Accion::Terminal(n) => callado(terminal(&n)),
        Accion::Subir(n) => proyectos::subir(&proyecto(&n)?),
        Accion::Bajar(n) => proyectos::bajar(&proyecto(&n)?),
        Accion::Registro(n) => proyectos::registro(&proyecto(&n)?),
        Accion::NuevaCuenta(n, c) => cuentas::agregar(&n, &c),
        Accion::QuitarCuenta(n) => cuentas::quitar(&n),
        Accion::Entrar(n) => cuentas::entrar(&n),
        Accion::Grande => callado(remoto::grande()),
        Accion::Configurar => callado(config::preparar().and_then(|p| abrir(&p.to_string_lossy()))),
        Accion::Inicio(si) => callado(inicio(si)),
        _ => Ok(String::new()),
    }
}
/// Abre Claude en una terminal, con esa cuenta y en su carpeta.
fn terminal(cuenta: &str) -> Result<(), String> {
    let c = chat::cuenta(cuenta).ok_or(t("Esa cuenta ya no está"))?;
    if *PRUEBA {
        log(&format!("terminal {cuenta}"));
        return Ok(());
    }
    let mut o = std::process::Command::new(config::c().claude.as_str());
    c.entorno(&mut o);
    const CONSOLA_NUEVA: u32 = 0x10;
    o.current_dir(&c.carpeta).creation_flags(CONSOLA_NUEVA).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ arrancar con Windows
use windows::Win32::System::Registry::*;
use windows::core::w;
const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

pub fn inicia_solo() -> bool {
    if *PRUEBA {
        return config::ajustes()["inicio"] == true;
    }
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Notch"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}
fn inicio(si: bool) -> Result<(), String> {
    if *PRUEBA {
        config::guardar(|j| j["inicio"] = si.into());
        return Ok(());
    }
    unsafe {
        if !si {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Notch")).ok().map_err(|e| e.message());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let v: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Notch"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2)
            .ok()
            .map_err(|e| e.message())
    }
}
