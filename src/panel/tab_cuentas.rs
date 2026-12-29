//! Dentro del chat: las cuentas que hay, entrar, quitar y agregar.
use super::*;

pub struct VistaCuentas {
    pub abierta: bool,
    pub ed: Editor,
}

/// Dentro del chat: las cuentas que hay, entrar, quitar y agregar.
pub(super) fn cuentas(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let (s, mut y) = (cuentas::SESIONES.lock().unwrap().clone(), y0);
    for c in chat::cuentas() {
        let w = l.texto(&c.nombre, x, y + 14., 160., 2, TEXTO);
        l.texto(&c.carpeta, x + w + 10., y + 14., x2 - x - w - 190., 0, GRIS);
        let e = s.get(&c.nombre);
        let (q, color) = match e {
            None => (t("Revisando…").into(), GRIS),
            Some(Sesion::Dentro(m)) => (
                if c.perfil.is_none() && c.nombre != chat::PRINCIPAL {
                    tf!("Usa la cuenta principal · {}", m)
                } else {
                    m.clone()
                },
                TENUE,
            ),
            Some(Sesion::Fuera) => (t("Falta iniciar sesión").into(), NARANJA),
            Some(Sesion::Entrando) => (t("Termina de entrar en tu navegador…").into(), AZUL),
            Some(Sesion::Mal(m)) => (m.clone(), ROJO),
        };
        l.texto(&q, x, y + 32., x2 - x - 190., 0, color);
        let mut i = x2;
        if c.nombre != chat::PRINCIPAL {
            let a = Accion::QuitarCuenta(c.nombre.clone());
            let ya = v.conf.as_ref().is_some_and(|c| c.0 == a);
            i = l.boton(if ya { t("¿Quitar?") } else { t("Quitar") }, i, y + 23., if ya { NARANJA } else { ROJO }, a)
        }
        if matches!(e, Some(Sesion::Fuera | Sesion::Mal(_))) {
            l.boton(t("Iniciar sesión"), i, y + 23., VERDE, Accion::Entrar(c.nombre.clone()));
        }
        y += 48.;
    }
    raya(l, x, x2, &mut y);
    l.texto(t("Agregar otra cuenta"), x, y + 12., 300., 2, TEXTO);
    y += 28.;
    let f = cuentas::CARPETA.lock().unwrap().clone();
    let fin = campo(l, &v.ct.ed, v.chat.foco, v.t, x - 4., x + 190., y, t("Nombre (por ejemplo, Trabajo)"));
    let i = l.boton(
        t("Agregar"),
        x2,
        y + 17.,
        if v.ct.ed.t.is_empty() || f.is_empty() { GRIS } else { VERDE },
        Accion::AgregarCuenta,
    );
    let r = [x + 200., y, i - 2., y + 34.];
    l.caja(r, 14., if l.encima(&r) { 0x2e2e2e } else { 0x222222 });
    l.icono("\u{E8B7}", x + 216., y + 17., 4, AZUL);
    l.texto(
        if f.is_empty() { t("Elegir la carpeta de su proyecto") } else { &f },
        x + 232.,
        y + 17.,
        r[2] - x - 242.,
        0,
        if f.is_empty() { TENUE } else { TEXTO },
    );
    l.zona(r, Accion::ElegirCarpeta);
    y = fin + 18.;
    l.texto(
        t("Al quitar una, su sesión y sus chats quedan guardados por si la vuelves a agregar"),
        x,
        y,
        x2 - x,
        6,
        GRIS,
    );
    y + 16.
}
