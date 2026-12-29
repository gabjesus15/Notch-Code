//! Notch: una pastilla en el borde de la pantalla (arriba o a un costado).
//! Música, mezclador, chats con Claude, pendientes, tus proyectos, otra PC y esta.
#![windows_subsystem = "windows"]
mod acciones;
mod adjuntos;
mod app;
mod cable;
mod chat;
mod config;
mod cuentas;
mod editor;
mod idioma;
mod imagen;
mod lienzo;
mod luces;
mod medios;
mod panel;
mod pc;
mod pendientes;
mod porta;
mod proyectos;
mod remoto;
#[allow(non_snake_case)]
mod sonido;
mod tiempo;
mod util;
mod visor;

fn main() -> windows::core::Result<()> {
    app::correr()
}
