//! La pastilla cerrada: qué dice, cuánto mide y cómo se dibuja.
use super::*;

#[derive(Default, PartialEq, Clone, Copy, Debug)]
pub(super) enum Tipo {
    #[default]
    Normal,
    Aviso,
    Musica,
    Volumen,
}

/// Lo que dice la pastilla cerrada.
#[derive(Default, PartialEq, Clone)]
pub(super) struct Resumen {
    pub(super) tipo: Tipo,
    pub(super) color: Color,
    pub(super) texto: String,
    pub(super) derecha: String,
    pub(super) abajo: String,
    pub(super) barra: Option<f32>,
}

impl App {
    pub(super) fn resumen(&self) -> Resumen {
        let r = |color, t: &str, de: String| Resumen { color, texto: t.into(), derecha: de, ..Default::default() };
        if let Some(n) = self.novedades.iter().find(|n| n.mal).or(self.novedades.last()).filter(|_| !self.ocupado) {
            return Resumen {
                tipo: Tipo::Aviso,
                abajo: n.detalle.clone(),
                ..r(
                    if n.chat.is_some() && n.mal {
                        NARANJA
                    } else if n.chat.is_some() {
                        AZUL
                    } else if n.mal {
                        ROJO
                    } else {
                        VERDE
                    },
                    &n.texto,
                    String::new(),
                )
            };
        }
        if let Some((t, aparato)) = self.son.cambio
            && t.elapsed() < Duration::from_millis(if aparato { 2600 } else { 1500 })
            && !self.abierto
        {
            let n = if aparato {
                self.son
                    .salidas
                    .iter()
                    .find(|s| s.0 == self.son.salida)
                    .map_or(crate::idioma::t("Otra salida").into(), |s| s.1.clone())
            } else {
                String::new()
            };
            return Resumen {
                tipo: Tipo::Volumen,
                barra: Some(if self.son.mudo { 0. } else { self.son.vol }),
                ..r(
                    if self.son.mudo { ROJO } else { TEXTO },
                    &n,
                    if self.son.mudo { "0".into() } else { format!("{:.0}", self.son.vol * 100.) },
                )
            };
        }
        if let Some(f) = self.alarma {
            let s = f.saturating_duration_since(Instant::now()).as_secs() + 1;
            return Resumen { barra: None, ..r(NARANJA, &format!("{}:{:02}", s / 60, s % 60), reloj()) };
        }
        let va = remoto::va();
        let barra = va.as_ref().map(|v| v.1);
        let chat =
            CHATS.lock().unwrap().iter().find_map(|c| {
                if let Estado::Trabaja(t) = &c.estado { Some((c.cuenta.clone(), t.clone())) } else { None }
            });
        if let Some(p) = self.suena() {
            return Resumen {
                tipo: Tipo::Musica,
                barra,
                ..r(if va.is_some() || chat.is_some() { AZUL } else { 0 }, &p.titulo, p.artista.clone())
            };
        }
        if let Some((n, f)) = va {
            return Resumen { barra, ..r(AZUL, &tf!("Mandando {}", n), format!("{:.0} %", f * 100.)) };
        }
        if let Some((c, t)) = chat {
            return Resumen { barra, ..r(AZUL, &c, t) };
        }
        r(0, &hoy(), reloj())
    }
    pub(super) fn cerrado(&self) -> (f32, f32) {
        let r = &self.res;
        let v = self.vertical();
        match r.tipo {
            Tipo::Aviso => {
                let a = 16. + self.l.medir(&r.texto, 300., 2);
                let b = if r.abajo.is_empty() { 0. } else { self.l.medir(&r.abajo, 400., 0) + 17. };
                (a.max(b).max(150.) + 2. * MARGEN, if r.abajo.is_empty() { CAB } else { CAB + 20. })
            }
            Tipo::Volumen if r.texto.is_empty() => {
                if v {
                    (38., 170.)
                } else {
                    (230., CAB)
                }
            }
            Tipo::Volumen => (self.l.medir(&r.texto, 300., 0).max(200.) + 2. * MARGEN + 20., 54.),
            _ if v => (38., if r.tipo == Tipo::Musica { 112. } else { 78. }),
            Tipo::Musica => (
                24. + 10.
                    + self.l.medir(&r.texto, 190., 2)
                    + if r.derecha.is_empty() { 0. } else { 8. + self.l.medir(&r.derecha, 110., 0) }
                    + 14.
                    + 18.
                    + if r.color != 0 { 14. } else { 0. }
                    + 26.,
                CAB,
            ),
            _ => (
                (if r.color == 0 { 0. } else { 16. }
                    + self.l.medir(&r.texto, 260., 2)
                    + if r.derecha.is_empty() { 0. } else { 22. + self.l.medir(&r.derecha, 200., 0) })
                .max(150.)
                    + 2. * MARGEN,
                CAB,
            ),
        }
    }
    /// La pastilla cerrada, en (x, y) con tamaño (w, h).
    pub(super) fn pastilla(
        l: &mut Lienzo,
        r: &Resumen,
        p: Option<&Pista>,
        v: bool,
        pico: f32,
        t: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let (x1, x2, yc) = (x + MARGEN, x + w - MARGEN, y + 17.);
        match r.tipo {
            Tipo::Aviso => {
                l.punto(x1, yc, r.color);
                l.texto(&r.texto, x1 + 16., yc, x2 - x1 - 16., 2, TEXTO);
                if !r.abajo.is_empty() {
                    l.texto(&r.abajo, x1 + 16., y + 38., x2 - x1 - 16., 0, TENUE);
                }
            }
            Tipo::Volumen => {
                let (b, g) = (r.barra.unwrap_or(0.), if r.color == ROJO { "\u{E74F}" } else { "\u{E767}" });
                if v && r.texto.is_empty() {
                    let m = x + w / 2.;
                    l.texto(&r.derecha, m - l.medir(&r.derecha, 40., 0) / 2., y + 18., 40., 0, TEXTO);
                    let (a, z) = (y + 34., y + h - 38.);
                    l.caja([m - 2.5, a, m + 2.5, z], 2.5, 0x333333);
                    if b > 0. {
                        l.caja([m - 2.5, z - (z - a) * b, m + 2.5, z], 2.5, TEXTO)
                    }
                    l.icono(g, m, y + h - 19., 4, r.color);
                } else {
                    if !r.texto.is_empty() {
                        l.texto(&r.texto, x1 + 24., y + 38., x2 - x1 - 24., 0, TENUE);
                    }
                    l.icono(g, x1 + 7., yc, 4, r.color);
                    let i = l.derecha(&r.derecha, x2, yc, 40., 0, TEXTO);
                    l.barra(x1 + 24., i.min(x2 - 22.) - 8., yc, b, 0., TEXTO, None);
                }
            }
            Tipo::Musica => {
                let c = p.and_then(|p| p.portada.as_ref()).map_or(VERDE, |i| i.color());
                let q = if v { [x + 7., y + 9., x + 31., y + 33.] } else { [x + 7., y + 5., x + 31., y + 29.] };
                match p.and_then(|p| p.portada.as_ref()) {
                    Some(i) => l.imagen(i, q, 7.),
                    None => {
                        l.caja(q, 7., 0x262626);
                        l.icono("\u{EC4F}", (q[0] + q[2]) / 2., (q[1] + q[3]) / 2., 7, TENUE)
                    }
                }
                if v {
                    l.ecualizador(x + w / 2. - 8.2, y + 52., 20., pico, t, c);
                    let h = reloj();
                    for (i, s) in h.split(':').enumerate() {
                        let q = l.medir(s, 30., 2);
                        l.texto(
                            s,
                            x + (w - q) / 2.,
                            y + 77. + i as f32 * 15.,
                            30.,
                            2,
                            if i == 0 { TEXTO } else { TENUE },
                        );
                    }
                } else {
                    let mut i = x + w - 13. - 16.5;
                    l.ecualizador(i, yc, 16., pico, t, c);
                    if r.color != 0 {
                        i -= 16.;
                        l.punto(i, yc, r.color)
                    }
                    let a = x + 41.;
                    let q = l.texto(&r.texto, a, yc, (i - a - 10.).min(190.), 2, TEXTO);
                    if !r.derecha.is_empty() {
                        l.texto(&r.derecha, a + q + 8., yc, i - a - q - 18., 0, TENUE);
                    }
                }
            }
            Tipo::Normal if v => {
                if r.color != 0 {
                    l.punto(x + w / 2. - 4., y + 15., r.color)
                }
                let s = if r.color == NARANJA && r.texto.contains(':') { r.texto.clone() } else { reloj() };
                for (i, s) in s.split(':').enumerate() {
                    let q = l.medir(s, 30., 2);
                    l.texto(s, x + (w - q) / 2., y + 38. + i as f32 * 17., 30., 2, if i == 0 { TEXTO } else { TENUE });
                }
            }
            Tipo::Normal => {
                let a = if r.color == 0 {
                    x1
                } else {
                    l.punto(x1, yc, r.color);
                    x1 + 16.
                };
                let i = if r.derecha.is_empty() { x2 } else { l.derecha(&r.derecha, x2, yc, 220., 0, TENUE) - 10. };
                l.texto(&r.texto, a, yc, i - a, 2, TEXTO);
            }
        }
        if let (Some(b), true) = (r.barra, matches!(r.tipo, Tipo::Normal | Tipo::Musica)) {
            if v {
                let (a, z) = (y + 10., y + h - 10.);
                l.caja([x + w - 4., a, x + w - 2., z], 1., LINEA);
                l.caja([x + w - 4., z - (z - a) * b, x + w - 2., z], 1., VERDE)
            } else {
                let (a, z) = (x + 12., x + w - 12.);
                l.caja([a, y + h - 3.5, z, y + h - 1.5], 1., LINEA);
                l.caja([a, y + h - 3.5, a + (z - a) * b, y + h - 1.5], 1., VERDE)
            }
        }
    }
}
