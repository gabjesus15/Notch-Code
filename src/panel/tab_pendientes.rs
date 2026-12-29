//! Notas de cosas por hacer, que se le pueden dar a un agente.
use super::*;

pub struct VistaPend {
    pub ed: Editor,
    pub sube: f32,
    pub editando: Option<u64>,
    pub asigna: Option<u64>,
    pub destinos: Vec<Destino>,
}

pub(super) fn pendientes(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let p = v.pe;
    let mut y = campo(
        l,
        &p.ed,
        v.chat.foco,
        v.t,
        x - 4.,
        x2 - 36.,
        y0 + 4.,
        if p.editando.is_some() {
            t("Escribe cómo queda y pulsa Enter")
        } else {
            t("Anota algo que tengas que hacer…")
        },
    );
    l.boton_icono(
        if p.editando.is_some() { "\u{E73E}" } else { "\u{E710}" },
        x2 - 12.,
        y0 + 21.,
        15.,
        4,
        if p.ed.t.is_empty() { GRIS } else { AZUL },
        Accion::Anotar,
    );
    y += 10.;
    let (lista, chats) = (pendientes::LISTA.lock().unwrap().clone(), CHATS.lock().unwrap());
    if lista.is_empty() {
        let m = (x + x2) / 2.;
        l.icono("\u{E73A}", m, y + 26., 5, GRIS);
        centrado(l, t("No tienes pendientes"), m, y + 54., 2, TEXTO);
        centrado(l, t("Lo que anotes se lo puedes dar a un agente para que lo resuelva"), m, y + 74., 0, TENUE);
        return y + 96.;
    }
    let orden: Vec<&Pendiente> = lista.iter().filter(|p| !p.hecho).chain(lista.iter().filter(|p| p.hecho)).collect();
    let info = INFO.lock().unwrap().clone();
    let ancho = x2 - x - 130.;
    let pinta = std::mem::replace(&mut l.pinta, false);
    let hs: Vec<(f32, f32)> = orden
        .iter()
        .map(|q| {
            let t = l.parrafo(&q.texto, 0., 0., ancho, 1, TEXTO).max(18.);
            (
                t,
                t + 18.
                    + if q.chat > 0 && chats.iter().any(|c| c.id == q.chat) { 18. } else { 0. }
                    + if p.asigna == Some(q.id) { p.destinos.len() as f32 * 30. + 34. } else { 0. },
            )
        })
        .collect();
    l.pinta = pinta;
    let hechos = orden.iter().filter(|p| p.hecho).count();
    let total: f32 = hs.iter().map(|h| h.1 + 4.).sum::<f32>();
    let alto = total.min((l.max_h - y - 60.).min(520.));
    l.chat = (total, alto);
    l.recorte([x - 6., y, x2 + 6., y + alto]);
    let mut yy = y - p.sube.min((total - alto).max(0.));
    for (q, (ht, h)) in orden.iter().zip(&hs) {
        let r = [x - 6., yy, x2 + 6., yy + h];
        if r[3] > y && r[1] < y + alto {
            let abierta = p.asigna == Some(q.id);
            if abierta || p.editando == Some(q.id) {
                l.caja(r, 10., 0x1a2632)
            } else if l.encima(&r) {
                l.caja(r, 10., 0x1a1a1a)
            }
            let c = [x, yy + 9., x + 18., yy + 27.];
            if q.hecho {
                l.caja(c, 9., 0x2c5a4a);
                l.icono("\u{E73E}", x + 9., yy + 18., 7, VERDE)
            } else {
                l.borde(c, 9., if l.encima(&c) { VERDE } else { 0x5a5a5a })
            }
            l.zona([x - 6., yy, x + 24., yy + 34.], Accion::Hecho(q.id));
            l.parrafo(&q.texto, x + 30., yy + 9., ancho, 1, if q.hecho { GRIS } else { TEXTO });
            let va = pendientes::va(q, &chats);
            if va != Va::Libre {
                let (dice, c) = match &va {
                    Va::Trabaja(q, s) => (format!("{q} · {}", dur(*s)), AZUL),
                    Va::Pide => (t("te pregunta algo").into(), NARANJA),
                    Va::Listo => (t("terminó, toca para verlo").into(), VERDE),
                    _ => (t("se detuvo, toca para seguir").into(), NARANJA),
                };
                l.punto(x + 30., yy + 18. + ht, c);
                l.texto(&format!("{} · {dice}", q.donde), x + 44., yy + 18. + ht, ancho, 0, c);
            }
            let borra = Accion::BorrarPendiente(q.id);
            let seguro = v.conf.as_ref().is_some_and(|c| c.0 == borra);
            l.boton_icono("\u{E74D}", x2 - 8., yy + 18., 12., 7, if seguro { NARANJA } else { GRIS }, borra);
            if seguro {
                l.derecha(t("¿Borrar?"), x2 - 24., yy + 18., 60., 0, NARANJA);
            } else if !q.hecho && va == Va::Libre {
                l.boton(
                    if abierta { t("Cerrar") } else { t("Asignar") },
                    x2 - 24.,
                    yy + 18.,
                    AZUL,
                    Accion::Asignar(q.id),
                );
            }
            if abierta {
                let mut yd = yy + ht + 20.;
                l.texto(t("¿En qué proyecto?"), x + 30., yd + 12., 200., 0, TENUE);
                yd += 26.;
                for d in &p.destinos {
                    let r = [x + 22., yd, x2, yd + 28.];
                    if l.encima(&r) {
                        l.caja(r, 8., 0x2a3a4a)
                    }
                    l.icono("\u{E8B7}", x + 38., yd + 14., 4, AZUL);
                    l.texto(&d.nombre, x + 54., yd + 14., 220., 1, TEXTO);
                    let falta = info.get(&d.cuenta).and_then(|i| queda(i, chat::LIMITES[0]));
                    let de = tf!("cuenta {}", d.cuenta);
                    l.derecha(
                        &falta.map_or(de.clone(), |f| format!("{de} · {}", tf!("queda {} %", por_ciento(f)))),
                        x2 - 10.,
                        yd + 14.,
                        190.,
                        0,
                        TENUE,
                    );
                    l.zona(r, Accion::Asigna(q.id, d.clone()));
                    yd += 30.;
                }
            }
            l.zona(r, if va != Va::Libre { Accion::VerChat(q.chat) } else { Accion::EditarPendiente(q.id) });
        }
        yy += h + 4.;
    }
    l.fin_recorte();
    y += alto + 4.;
    if hechos > 0 {
        let s = v.conf.as_ref().is_some_and(|c| c.0 == Accion::BorrarHechos);
        l.boton(
            if s { t("¿Seguro?") } else { t("Borrar los hechos") },
            x2,
            y + 15.,
            if s { NARANJA } else { TENUE },
            Accion::BorrarHechos,
        );
        y += 30.;
    }
    y + 6.
}
