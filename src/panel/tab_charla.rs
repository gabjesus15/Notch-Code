//! Los chats con Claude: cuentas, mensajes, permisos y el campo para escribir.
use super::*;

pub(super) fn charla(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let (vc, mut y) = (v.chat, y0);
    let chats = CHATS.lock().unwrap();
    // Cuentas
    let mut i = x - 4.;
    let todas = chat::cuentas();
    for c in todas.iter().map(|c| c.nombre.as_str()) {
        let ya = c == vc.cuenta;
        let (mut p, mut color) = (false, VERDE);
        for q in chats.iter().filter(|q| q.cuenta == c) {
            if q.pide.is_some() {
                p = true;
                color = NARANJA;
                break;
            }
            if q.estado != Estado::Libre {
                p = true;
                color = AZUL
            } else if q.sin_leer && !p {
                p = true
            }
        }
        let w = l.medir(c, 120., 2) + 22. + if p { 13. } else { 0. };
        if i + w > x2 - 126. {
            i = x - 4.;
            y += 30.
        }
        let r = [i, y + 3., i + w, y + 29.];
        if ya {
            l.caja(r, 13., 0x23405c)
        } else if l.encima(&r) {
            l.caja(r, 13., 0x1c1c1c)
        }
        if p {
            l.punto(i + 9., y + 16., color)
        }
        l.texto(c, i + 11. + if p { 13. } else { 0. }, y + 16., 120., 2, if ya { TEXTO } else { TENUE });
        l.zona(r, Accion::Cuenta(c.into()));
        i += w + 4.;
    }
    let yi = y0 + 16.;
    l.boton_icono("\u{E710}", x2 - 12., yi, 14., 4, TENUE, Accion::NuevoChat);
    l.boton_icono("\u{E81C}", x2 - 44., yi, 14., 4, if vc.historial { TEXTO } else { TENUE }, Accion::Historial);
    l.boton_icono("\u{E756}", x2 - 108., yi, 14., 4, TENUE, Accion::Terminal(vc.cuenta.clone()));
    l.boton_icono("\u{E8FA}", x2 - 76., yi, 14., 4, if v.ct.abierta { TEXTO } else { TENUE }, Accion::Cuentas);
    y += 36.;
    if v.ct.abierta {
        drop(chats);
        return cuentas(l, v, x, x2, y);
    }
    let alto = (l.max_h - y - 130.).min(420.);
    let caja = [x - 6., y, x2 + 6., y + alto];
    if vc.historial {
        let mut v2: Vec<_> = chats.iter().filter(|c| c.cuenta == vc.cuenta && !c.mensajes.is_empty()).collect();
        v2.sort_by_key(|c| std::cmp::Reverse(c.id));
        l.texto(
            if v2.is_empty() { t("Todavía no hay chats con esta cuenta") } else { t("Tus chats con esta cuenta") },
            x,
            y + 10.,
            300.,
            0,
            TENUE,
        );
        y += 24.;
        l.recorte([x - 6., y, x2 + 6., caja[3]]);
        l.chat = (v2.len() as f32 * 32., alto - 24.);
        let mut yy = y - (l.chat.0 - l.chat.1).max(0.) + vc.baja;
        for c in v2 {
            let r = [x - 6., yy, x2 + 6., yy + 30.];
            if c.id == vc.id {
                l.caja(r, 8., 0x1a2632)
            } else if l.encima(&r) {
                l.caja(r, 8., 0x1c1c1c)
            }
            l.boton_icono("\u{E74D}", x2 - 8., yy + 15., 12., 7, GRIS, Accion::BorrarChat(c.id));
            if v.conf.as_ref().is_some_and(|q| q.0 == Accion::BorrarChat(c.id)) {
                l.derecha(t("¿Borrar?"), x2 - 24., yy + 15., 60., 0, NARANJA);
            }
            l.texto(&c.titulo, x + 4., yy + 15., x2 - x - 170., 1, TEXTO);
            if let Estado::Trabaja(q) = &c.estado {
                l.derecha(q, x2 - 26., yy + 15., 130., 0, AZUL);
            }
            l.zona(r, Accion::VerChat(c.id));
            yy += 32.;
        }
        l.fin_recorte();
        return y + alto - 24. + 10.;
    }
    let vacio = vec![];
    let c = chats.iter().find(|c| c.id == vc.id);
    let ms = c.map_or(&vacio, |c| &c.mensajes);
    // Se mide todo para saber desde donde dibujar; los parrafos quedan guardados y no se vuelven a calcular
    let ancho = x2 - x - 4.;
    let mut hs = Vec::with_capacity(ms.len());
    let pinta = std::mem::replace(&mut l.pinta, false);
    for m in ms {
        hs.push(
            if m.archivos.is_empty() {
                0.
            } else {
                fotos(l, &m.archivos, 0., 0., ancho, false) + if m.texto.is_empty() { 4. } else { 0. }
            } + if m.texto.is_empty() {
                0.
            } else {
                match m.quien {
                    Quien::Yo => l.parrafo(&m.texto, 0., 0., ancho * 0.78 - 24., 1, TEXTO) + 26.,
                    Quien::Claude => l.parrafo(&m.texto, 0., 0., ancho, 0, TEXTO) + 12.,
                    Quien::Paso => 19.,
                    Quien::Nota => l.parrafo(&m.texto, 0., 0., ancho - 18., 1, TENUE) + 8.,
                }
            },
        )
    }
    let mut total: f32 = hs.iter().sum::<f32>() + 8.;
    let parcial = &c.map_or(String::new(), |c| chat::separar(&c.parcial, "").0);
    if !parcial.is_empty() {
        total += l.parrafo(parcial, 0., 0., ancho, 0, TEXTO) + 12.
    }
    if c.is_some_and(|c| c.estado != Estado::Libre) {
        total += 26.
    }
    if let Some(p) = c.and_then(|c| c.pide.as_ref()) {
        total += pide(l, p, x, x2, 0.) + 6.
    }
    l.pinta = pinta;
    l.chat = (total, alto);
    l.recorte(caja);
    if ms.is_empty() && c.is_none_or(|c| c.estado == Estado::Libre) {
        let m = (x + x2) / 2.;
        l.icono("\u{E8BD}", m, y + alto / 2. - 26., 5, GRIS);
        let s = if vc.cuenta == chat::PRINCIPAL {
            t("Escríbele a tu Claude").to_string()
        } else {
            tf!("Escríbele al Claude de {}", vc.cuenta)
        };
        let q = l.medir(&s, 400., 2);
        l.texto(&s, m - q / 2., y + alto / 2. + 4., 400., 2, TEXTO);
        let t = todas.iter().find(|c| c.nombre == vc.cuenta).map_or("", |c| c.carpeta.as_str());
        let q = l.medir(t, 400., 0);
        l.texto(t, m - q / 2., y + alto / 2. + 24., 400., 0, TENUE);
    }
    let mut yy = caja[3] - total + vc.baja + 4.;
    if total < alto {
        yy = y + 4.
    }
    for (n, (m, h)) in ms.iter().zip(&hs).enumerate() {
        if yy < caja[3] && yy + h > caja[1] {
            // Las tuyas van encima de tu texto; las de Claude, debajo del suyo
            let (yo, p) = (m.quien == Quien::Yo, std::mem::replace(&mut l.pinta, false));
            let ha = if m.archivos.is_empty() { 0. } else { fotos(l, &m.archivos, 0., 0., ancho, false) };
            l.pinta = p;
            if ha > 0. {
                fotos(l, &m.archivos, if yo { x2 } else { x }, if yo { yy + 2. } else { yy + h - ha }, ancho, yo);
            }
            let (yy, h) = (if yo { yy + ha } else { yy }, h - ha);
            match m.quien {
                _ if m.texto.is_empty() => {}
                Quien::Yo => {
                    let q = l.pinta;
                    l.pinta = false;
                    let w = l.parrafo_ancho(&m.texto, 0., 0., ancho * 0.78 - 24., 1, TEXTO).0;
                    l.pinta = q;
                    l.caja([x2 - w - 24., yy + 2., x2, yy + h - 8.], 13., 0x23405c);
                    l.parrafo(&m.texto, x2 - w - 12., yy + 10., ancho * 0.78 - 24., 1, TEXTO);
                }
                Quien::Claude => {
                    l.parrafo(&m.texto, x, yy + 2., ancho, 0, TEXTO);
                    let r = [x - 6., yy, x2, yy + h];
                    if l.encima(&r) {
                        l.caja([x2 - 24., yy, x2, yy + 24.], 8., 0x262626);
                        l.boton_icono("\u{E8C8}", x2 - 12., yy + 12., 12., 7, TEXTO, Accion::Copiar(n))
                    }
                }
                Quien::Paso => {
                    l.icono("\u{E90F}", x + 6., yy + 9., 7, GRIS);
                    l.texto(&m.texto, x + 18., yy + 9., ancho - 18., 6, GRIS);
                }
                Quien::Nota => {
                    l.caja([x, yy + 2., x + 2., yy + h - 6.], 1., GRIS);
                    l.parrafo(&m.texto, x + 10., yy, ancho - 18., 1, TENUE);
                }
            }
        }
        yy += h;
    }
    if !parcial.is_empty() {
        yy += l.parrafo(parcial, x, yy + 2., ancho, 0, TEXTO) + 12.
    }
    if let Some(c) = c {
        if let Estado::Trabaja(t) = &c.estado {
            for k in 0..3 {
                let f = ((v.t * 4. - k as f32 * 0.7).sin() + 1.) / 2.;
                l.caja([x + k as f32 * 7., yy + 10., x + 4. + k as f32 * 7., yy + 14.], 2., mezcla(0x3a3a3a, AZUL, f))
            }
            l.texto(
                &format!(
                    "{t}{}",
                    c.desde.map_or(String::new(), |d| format!(" · {}", dur(d.elapsed().as_secs() as i64)))
                ),
                x + 28.,
                yy + 12.,
                ancho - 30.,
                0,
                TENUE,
            );
            yy += 26.;
        }
        if let Some(p) = &c.pide {
            pide(l, p, x, x2, yy);
        }
    }
    l.fin_recorte();
    y = caja[3] + 6.;
    // Campo
    let ocupado = c.is_some_and(|c| c.estado != Estado::Libre);
    let q = std::mem::replace(&mut l.pinta, false);
    let h = l.campo(&vc.ed.t, (0, 0), None, 0., 0., x2 - x - 62.).clamp(18., 126.);
    l.pinta = q;
    let ha = if vc.adj.is_empty() { 0. } else { 62. };
    let r = [x - 4., y, x2 + 4., y + h + 18. + ha];
    l.caja(r, 16., 0x1a1a1a);
    l.borde(r, 16., if vc.foco { 0x4a6f94 } else { 0x333333 });
    for (n, a) in vc.adj.iter().enumerate().take(9) {
        let i = x + 8. + n as f32 * 58.;
        let q = [i, y + 9., i + 52., y + 61.];
        cuadrito(l, a, q, 8.);
        l.caja([q[2] - 17., q[1] + 2., q[2] - 2., q[1] + 17.], 7.5, 0x0b0b0b);
        l.boton_icono("\u{E711}", q[2] - 9.5, q[1] + 9.5, 7.5, 7, TEXTO, Accion::QuitarAdjunto(n));
    }
    let y = y + ha;
    let (cx, cy) = (x + 10., y + 9.);
    l.boton_icono(
        if ocupado && vc.ed.t.is_empty() && vc.adj.is_empty() { "\u{E71A}" } else { "\u{E74A}" },
        x2 - 14.,
        r[3] - 18.,
        14.,
        4,
        if ocupado && vc.ed.t.is_empty() && vc.adj.is_empty() {
            ROJO
        } else if vc.ed.t.is_empty() && vc.adj.is_empty() {
            GRIS
        } else {
            AZUL
        },
        if ocupado && vc.ed.t.is_empty() && vc.adj.is_empty() { Accion::Parar } else { Accion::Enviar },
    );
    if vc.ed.t.is_empty() {
        l.texto(t("Escribe aquí…"), cx, cy + 9., 300., 1, GRIS);
    }
    l.recorte([cx - 2., y + 4., x2 - 36., r[3] - 4.]);
    // Si es largo se ve la parte donde esta el cursor
    let baja = if l.pinta {
        l.campo(&vc.ed.t, (0, 0), None, cx, cy, x2 - x - 62.);
        l.campo_lugar(vc.ed.c).map_or(0., |p| (p.1 + p.2 - cy - h).max(0.))
    } else {
        0.
    };
    if baja > 0. {
        l.caja([cx - 2., y + 4., x2 - 36., r[3] - 4.], 0., 0x1a1a1a)
    }
    if l.pinta && (baja > 0. || vc.foco) {
        l.campo(&vc.ed.t, vc.ed.sel(), (vc.foco && v.t.fract() < 0.6).then_some(vc.ed.c), cx, cy - baja, x2 - x - 62.);
    }
    l.zona([x - 4., y, x2 - 34., r[3]], Accion::Campo);
    l.fin_recorte();
    // Abajo: adjuntar, modelo, esfuerzo y lo que queda
    let yb = r[3] + 16.;
    let info = INFO.lock().unwrap().get(&vc.cuenta).cloned().unwrap_or_default();
    let (sel, esf, apl) = c.map_or(("", "", None), |c| (c.modelo.as_str(), c.esfuerzo.as_str(), c.aplicado.as_ref()));
    let m = info
        .modelos
        .iter()
        .find(|m| if sel.is_empty() { apl.is_some_and(|a| a.0 == m.id) && !m.automatico() } else { m.valor == sel })
        .or(info.modelos.iter().find(|m| m.automatico()));
    l.boton_icono("\u{E723}", x + 8., yb, 13., 4, TENUE, Accion::Adjuntar);
    let mut i = x + 26.;
    let nivel = if esf.is_empty() { apl.map_or("", |a| a.1.as_str()) } else { esf };
    for (s, q) in [
        (m.map_or(t("Modelo").into(), |m| m.nombre.clone()), Menu::Modelo),
        (if nivel.is_empty() { t("Esfuerzo").into() } else { tf!("Esfuerzo {}", niveles(nivel)) }, Menu::Esfuerzo),
    ] {
        i = desplegable(l, &s, i, yb, vc.menu == Some(q), TENUE, Accion::Menu(q))
    }
    let (corto, semana) = (queda(&info, chat::LIMITES[0]), queda(&info, chat::LIMITES[1]));
    let t = match (corto, semana) {
        (Some(a), Some(b)) => tf!("Te queda {} % · semana {} %", por_ciento(a), por_ciento(b)),
        _ => t("Cuánto te queda").into(),
    };
    let poco = corto.is_some_and(|q| q < 0.15) || semana.is_some_and(|q| q < 0.1);
    let w = l.medir(&t, 260., 6) + 28.;
    desplegable(
        l,
        &t,
        x2 + 4. - w,
        yb,
        vc.menu == Some(Menu::Limites),
        if poco { NARANJA } else { TENUE },
        Accion::Menu(Menu::Limites),
    );
    if let Some(q) = vc.menu {
        let n = l.zonas.len();
        menu(l, q, &info, c, sel, esf, nivel, m, x, x2, r[1] - 8.);
        l.zonas.rotate_left(n); // lo del menu va primero: esta encima de todo
    }
    yb + 22.
}

/// Lo que queda de ese limite, de 0 a 1. Si ya paso su hora de renovarse, todo.
pub(super) fn queda(info: &chat::Info, clave: &str) -> Option<f32> {
    info.limites
        .iter()
        .find(|l| l.0 == clave)
        .map(|l| if l.2 < crate::tiempo::ahora_utc() { 1. } else { (1. - l.1).max(0.) })
}

pub(super) fn por_ciento(f: f32) -> String {
    format!("{:.0}", f * 100.)
}

pub fn niveles(e: &str) -> &str {
    match e {
        "low" => t("bajo"),
        "medium" => t("medio"),
        "high" => t("alto"),
        "xhigh" => t("muy alto"),
        "max" => t("máximo"),
        x => x,
    }
}

/// Una miniatura recortada al cuadro; si no es foto ni video, su icono.
pub(super) fn cuadrito(l: &mut Lienzo, a: &str, r: [f32; 4], radio: f32) {
    l.caja(r, radio, 0x262626);
    let (cx, cy, t) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2., adjuntos::tipo(a));
    if t == Tipo::Otro {
        l.icono("\u{E8A5}", cx, cy, 5, TENUE);
        return;
    }
    match if l.pinta { adjuntos::mini(a, crate::app::avisar_vivo) } else { None } {
        Some(i) => l.imagen(&i, r, radio),
        None => l.icono(if t == Tipo::Video { "\u{E714}" } else { "\u{E91B}" }, cx, cy, 5, GRIS),
    }
    if t == Tipo::Video {
        let q = ((r[3] - r[1]) * 0.17).clamp(8., 20.);
        l.caja([cx - q, cy - q, cx + q, cy + q], q, 0x0b0b0b);
        l.icono("\u{E768}", cx + 1., cy, if q > 12. { 4 } else { 7 }, TEXTO)
    }
}

/// Las fotos, videos y archivos de un mensaje, desde `x` (o hasta `x` si va a la derecha). Un clic los abre. Devuelve
/// su alto.
pub(super) fn fotos(l: &mut Lienzo, v: &[String], x: f32, y: f32, ancho: f32, derecha: bool) -> f32 {
    let media: Vec<&String> = v.iter().filter(|a| adjuntos::tipo(a) != Tipo::Otro).collect();
    let mut yy = y;
    let (w, h, por) = if media.len() == 1 {
        (300., 190., 1)
    } else {
        let w = ((ancho - 12.) / 3.).min(176.);
        (w, w * 0.7, 3)
    };
    for f in media.chunks(por) {
        let mut i = if derecha { x - f.len() as f32 * (w + 6.) + 6. } else { x };
        for a in f {
            let r = [i, yy, i + w, yy + h];
            cuadrito(l, a, r, 12.);
            if l.encima(&r) {
                l.borde(r, 12., AZUL)
            }
            l.zona(r, Accion::VerArchivo(a.to_string()));
            i += w + 6.
        }
        yy += h + 6.;
    }
    for a in v.iter().filter(|a| adjuntos::tipo(a) == Tipo::Otro) {
        let n = adjuntos::nombre(a);
        let w = l.medir(&n, 300., 1).min(300.) + 46.;
        let i = if derecha { x - w } else { x };
        let r = [i, yy, i + w, yy + 34.];
        l.caja(r, 10., if l.encima(&r) { 0x333333 } else { 0x262626 });
        l.icono("\u{E8A5}", i + 18., yy + 17., 4, AZUL);
        l.texto(&n, i + 34., yy + 17., 300., 1, TEXTO);
        l.zona(r, Accion::VerArchivo(a.clone()));
        yy += 40.;
    }
    yy - y
}

/// La tarjeta de permiso o de pregunta. Devuelve su alto.
pub(super) fn pide(l: &mut Lienzo, p: &chat::Pide, x: f32, x2: f32, y0: f32) -> f32 {
    let q = std::mem::replace(&mut l.pinta, false);
    let an = x2 - x - 24.;
    let mut alto = 0.;
    for v in 0..2 {
        if v == 1 {
            l.pinta = q;
            if !q {
                break;
            }
            l.caja([x, y0, x2, y0 + alto], 12., 0x1f1a12);
            l.borde([x, y0, x2, y0 + alto], 12., 0x6b4a17)
        }
        let mut y = y0 + 10.;
        if let Some((q, op)) = p.preguntas.get(p.respuestas.len()) {
            y += l.parrafo(&format!("**{q}**"), x + 12., y, an, 0, TEXTO) + 8.;
            for (o, d) in op {
                let h = if d.is_empty() { 28. } else { 24. + l.parrafo(d, x + 22., y + 21., an - 20., 1, TENUE) };
                let r = [x + 12., y, x2 - 12., y + h];
                l.caja(r, 8., if l.encima(&r) { 0x3a3a3a } else { 0x262626 });
                l.texto(o, x + 22., y + if d.is_empty() { 14. } else { 12. }, an - 20., 2, AZUL);
                if !d.is_empty() {
                    l.parrafo(d, x + 22., y + 21., an - 20., 1, TENUE);
                }
                l.zona(r, Accion::Opcion(o.clone()));
                y += h + 5.;
            }
            l.texto(t("o escribe otra respuesta abajo"), x + 12., y + 8., an, 6, GRIS);
            y += 20.;
        } else {
            l.texto(&tf!("Pide permiso: {}", p.herramienta), x + 12., y + 8., an, 2, NARANJA);
            y += 22.;
            if !p.detalle.is_empty() {
                let t: String = p.detalle.lines().take(8).collect::<Vec<_>>().join("\n");
                y += l.parrafo(&t, x + 12., y, an, 2, TEXTO) + 8.
            }
            let i = l.boton(t("Permitir"), x2 - 12., y + 13., VERDE, Accion::Permiso(true, false));
            let i = if p.siempre.is_some() {
                l.boton(t("Siempre en este chat"), i, y + 13., AZUL, Accion::Permiso(true, true))
            } else {
                i
            };
            l.boton(t("No"), i, y + 13., ROJO, Accion::Permiso(false, false));
            y += 28.;
        }
        alto = y + 8. - y0;
    }
    l.pinta = q;
    alto
}
