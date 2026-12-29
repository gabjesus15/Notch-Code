//! Las listas que salen debajo del chat: modelo, esfuerzo y lo que te queda.
use super::*;

pub(super) fn desplegable(l: &mut Lienzo, t: &str, x: f32, yc: f32, ya: bool, c: Color, a: Accion) -> f32 {
    let w = l.medir(t, 260., 6) + 28.;
    let r = [x, yc - 12., x + w, yc + 12.];
    if ya {
        l.caja(r, 8., 0x2e2e2e)
    } else if l.encima(&r) {
        l.caja(r, 8., 0x222222)
    }
    l.texto(t, x + 8., yc, w, 6, c);
    l.icono(if ya { "\u{E70E}" } else { "\u{E70D}" }, x + w - 11., yc, 7, GRIS);
    l.zona(r, a);
    x + w + 4.
}

pub(super) fn miles(n: u64) -> String {
    match n {
        1_000_000 => t("1 millón").into(),
        1_000_001.. => tf!("{} millones", num(n as f64 / 1e6, 1)),
        1000.. => tf!("{} mil", n / 1000),
        _ => n.to_string(),
    }
}

/// La lista que sale hacia arriba, con su borde de abajo en `yf`.
#[allow(clippy::too_many_arguments)]
pub(super) fn menu(
    l: &mut Lienzo,
    q: Menu,
    info: &chat::Info,
    c: Option<&chat::Chat>,
    sel: &str,
    esf: &str,
    nivel: &str,
    m: Option<&chat::Modelo>,
    x: f32,
    x2: f32,
    yf: f32,
) {
    let filas: Vec<(String, String, bool, Accion)> = match q {
        Menu::Modelo => info
            .modelos
            .iter()
            .map(|m| {
                (
                    if m.automatico() { tf!("Automático ({})", m.nombre) } else { m.nombre.clone() },
                    m.detalle(),
                    m.valor == sel,
                    Accion::Modelo(m.valor.clone()),
                )
            })
            .collect(),
        Menu::Esfuerzo => std::iter::once((
            if esf.is_empty() && !nivel.is_empty() {
                tf!("Automático ({})", niveles(nivel))
            } else {
                t("Automático").into()
            },
            t("el de esta cuenta").into(),
            esf.is_empty(),
            Accion::Esfuerzo(String::new()),
        ))
        .chain(m.map_or(vec!["low".into(), "medium".into(), "high".into()], |m| m.esfuerzos.clone()).into_iter().map(
            |e| {
                (
                    niveles(&e)
                        .chars()
                        .next()
                        .unwrap_or(' ')
                        .to_uppercase()
                        .chain(niveles(&e).chars().skip(1))
                        .collect(),
                    match e.as_str() {
                        "low" => t("rápido, gasta menos"),
                        "high" => t("piensa más"),
                        "xhigh" => t("piensa mucho"),
                        "max" => t("tarda y gasta lo máximo"),
                        _ => "",
                    }
                    .into(),
                    e == esf,
                    Accion::Esfuerzo(e.clone()),
                )
            },
        ))
        .collect(),
        Menu::Limites => vec![],
    };
    if q == Menu::Limites {
        let r = [x2 - 356., yf - 62. - info.limites.len().max(1) as f32 * 44. - 24., x2 + 4., yf];
        l.caja(r, 12., 0x1c1c1c);
        l.borde(r, 12., 0x3a3a3a);
        l.zona(r, Accion::Nada);
        let (a, b, mut y) = (r[0] + 14., r[2] - 14., r[1] + 8.);
        if info.limites.is_empty() {
            l.texto(t("Preguntándole a Claude…"), a, y + 18., 300., 0, TENUE);
            y += 44.
        }
        let mut fila = |l: &mut Lienzo, n: &str, f: f32, dice: String, s: String| {
            l.texto(n, a, y + 12., 150., 2, TEXTO);
            l.derecha(&dice, b, y + 12., 210., 0, if f < 0.12 { NARANJA } else { TEXTO });
            l.barra(a, a + 130., y + 31., f, 0., if f < 0.12 { NARANJA } else { VERDE }, None);
            l.derecha(&s, b, y + 31., 190., 6, GRIS);
            y += 44.;
        };
        for (n, _, hasta) in &info.limites {
            let f = queda(info, n).unwrap_or(1.);
            let n = match n.as_str() {
                "five_hour" => t("5 horas"),
                "seven_day" => t("Semana"),
                "seven_day_opus" => t("Semana, Opus"),
                _ => t("Semana, Sonnet"),
            };
            let s = if *hasta < crate::tiempo::ahora_utc() {
                t("ya se renovó").into()
            } else {
                tf!("se renueva {}", crate::tiempo::cuando(*hasta))
            };
            fila(l, n, f, tf!("queda {} %", por_ciento(f)), s)
        }
        match c.and_then(|c| c.contexto).unwrap_or((0, 0)) {
            (_, 0) => fila(l, t("Este chat"), 1., t("sin empezar").into(), t("se ve al primer mensaje").into()),
            (u, de) => {
                let n = de.saturating_sub(u);
                fila(
                    l,
                    t("Este chat"),
                    n as f32 / de as f32,
                    tf!("quedan {} tokens", miles(n)),
                    tf!("usados {} de {}", miles(u), miles(de)),
                )
            }
        }
        let v = (crate::tiempo::ahora_utc() - info.visto) / 60;
        l.texto(
            &if info.visto > 0 && v > 5 {
                tf!("Límites vistos hace {}; Claude los da en porcentaje, no en tokens", dur(v * 60))
            } else {
                t("Claude da los límites en porcentaje, no en tokens").into()
            },
            a,
            r[3] - 15.,
            b - a,
            6,
            GRIS,
        );
        return;
    }
    let n = filas.len().max(1) as f32;
    let r = [x + 20., yf - n * 34. - 12., x + 400., yf];
    l.caja(r, 12., 0x1c1c1c);
    l.borde(r, 12., 0x3a3a3a);
    let mut y = r[1] + 6.;
    if filas.is_empty() {
        l.texto(t("Preguntándole a Claude qué modelos tienes…"), r[0] + 14., y + 17., 340., 0, TENUE);
    }
    for (nombre, d, ya, a) in filas {
        let q = [r[0] + 6., y, r[2] - 6., y + 34.];
        if l.encima(&q) {
            l.caja(q, 8., 0x2e2e2e)
        }
        let w = l.texto(&nombre, q[0] + 26., y + 17., 200., 1, TEXTO);
        l.texto(&d, q[0] + 36. + w, y + 17., q[2] - q[0] - w - 42., 0, GRIS);
        if ya {
            l.icono("\u{E73E}", q[0] + 13., y + 17., 7, VERDE)
        }
        l.zona(q, a);
        y += 34.;
    }
    l.zona(r, Accion::Nada);
}
