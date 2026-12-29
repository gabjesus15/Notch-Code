//! Mezclador: el volumen general, el micrófono, cada programa y por dónde suena.
use super::*;

/// Fila de volumen: silencio, nombre, barra y numero.
pub(super) fn fila(
    l: &mut Lienzo,
    v: &Vista,
    x: f32,
    x2: f32,
    y: f32,
    nombre: &str,
    canal: Canal,
    icono: &str,
    img: Option<&std::sync::Arc<crate::imagen::Imagen>>,
    (vol, mudo, pico): (f32, bool, f32),
    c: Color,
) {
    let (yc, a) = (y + 16., Accion::Desliza(canal.clone()));
    let vol = v.desl.as_ref().filter(|(q, _)| *q == a).map_or(vol, |q| q.1);
    let mic = canal == Canal::Mic;
    let mut xb = x + 30.;
    if let Some(i) = img {
        l.imagen(i, [x, yc - 9., x + 18., yc + 9.], 4.)
    } else {
        l.icono(icono, x + 9., yc, 4, if mudo { ROJO } else { TEXTO })
    }
    if !nombre.is_empty() {
        l.texto(nombre, x + 30., yc, 134., 1, if mudo { GRIS } else { TEXTO });
        xb = x + 172.
    }
    l.barra(xb, x2 - 74., yc, vol, if mudo { 0. } else { pico * vol }, if mudo { GRIS } else { c }, Some(a));
    l.derecha(&format!("{:.0}", vol * 100.), x2 - 36., yc, 40., 0, TENUE);
    l.boton_icono(
        match (mic, mudo) {
            (true, true) => "\u{EC54}",
            (true, false) => "\u{E720}",
            (_, true) => "\u{E74F}",
            _ => "\u{E767}",
        },
        x2 - 12.,
        yc,
        13.,
        4,
        if mudo { ROJO } else { TENUE },
        Accion::Mudo(canal, !mudo),
    );
}

pub(super) fn sonido(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let (s, mut y) = (v.son, y0);
    fila(l, v, x, x2, y, t("General"), Canal::General, "\u{E767}", None, (s.vol, s.mudo, v.pico), 0xa0a0a0);
    y += F;
    if let Some((a, m)) = s.mic {
        fila(l, v, x, x2, y, t("Micrófono"), Canal::Mic, "\u{E720}", None, (a, m, 0.), AZUL);
        y += F
    }
    y += 3.;
    raya(l, x, x2, &mut y);
    for p in s.apps.iter().take(9) {
        fila(
            l,
            v,
            x,
            x2,
            y,
            &p.nombre,
            Canal::App(p.clave.clone()),
            "\u{E7F5}",
            p.icono.as_ref(),
            (p.vol, p.mudo, p.pico),
            p.icono.as_ref().map_or(VERDE, |i| i.color()),
        );
        y += F
    }
    if s.apps.is_empty() {
        l.texto(t("Ningún programa está usando el sonido"), x, y + 14., 300., 0, TENUE);
        y += 28.
    }
    y += 3.;
    raya(l, x, x2, &mut y);
    l.texto(t("Suena por"), x, y + 10., 200., 0, TENUE);
    y += 22.;
    for (id, n) in s.salidas.iter().take(8) {
        let (r, ya) = ([x - 6., y, x2, y + 26.], *id == s.salida);
        if l.encima(&r) {
            l.caja(r, 7., 0x1c1c1c)
        }
        l.icono(
            if ["head", "auric", "audíf"].iter().any(|s| n.to_lowercase().contains(s)) {
                "\u{E7F6}"
            } else {
                "\u{E7F5}"
            },
            x + 9.,
            y + 13.,
            4,
            if ya { VERDE } else { GRIS },
        );
        l.texto(n, x + 30., y + 13., x2 - x - 60., 1, if ya { TEXTO } else { TENUE });
        if ya {
            l.icono("\u{E73E}", x2 - 14., y + 13., 4, VERDE)
        }
        l.zona(r, Accion::Salida(id.clone()));
        y += 27.;
    }
    y + 8.
}
