//! Lo que suena: portada, avance, botones y lo demás que esté abierto.
use super::*;

pub(super) fn musica(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let mut y = y0 + 4.;
    let Some(i) = medios::principal(v.pistas) else {
        l.icono("\u{EC4F}", x + 30., y + 30., 5, GRIS);
        l.texto(t("No suena nada"), x + 64., y + 20., 200., 2, TEXTO);
        l.texto(t("Pon música o un video y lo manejas desde aquí"), x + 64., y + 40., 300., 0, TENUE);
        l.boton(t("Abrir Spotify"), x2, y + 30., VERDE, Accion::Abrir("spotify:".into()));
        return y + 72.;
    };
    let p = &v.pistas[i];
    let r = [x, y, x + 88., y + 88.];
    let c = match &p.portada {
        Some(i) => {
            l.imagen(i, r, 12.);
            i.color()
        }
        None => {
            l.caja(r, 12., 0x262626);
            l.icono("\u{EC4F}", x + 44., y + 44., 5, TENUE);
            VERDE
        }
    };
    if p.nombre == "Spotify" {
        l.zona(r, Accion::Abrir("spotify:".into()))
    }
    let a = x + 104.;
    if p.sonando {
        l.ecualizador(x2 - 18., y + 12., 18., v.pico, v.t, c)
    }
    l.texto(&p.titulo, a, y + 12., x2 - a - 28., 3, TEXTO);
    l.texto(
        &if p.artista.is_empty() { p.nombre.clone() } else { format!("{} · {}", p.artista, p.nombre) },
        a,
        y + 33.,
        x2 - a - 28.,
        0,
        if p.sonando { mezcla(c, TENUE, 0.35) } else { TENUE },
    );
    let ba = Accion::Buscar(p.app.clone());
    let f = v.desl.as_ref().filter(|(q, _)| *q == ba).map(|x| x.1).unwrap_or(if p.dur > 0. {
        (p.ahora() / p.dur) as f32
    } else {
        0.
    });
    if p.dur > 0. {
        l.texto(&reloj(f as f64 * p.dur), a, y + 54., 50., 6, TENUE);
        l.derecha(&reloj(p.dur), x2, y + 54., 50., 6, TENUE);
        l.barra(a + 40., x2 - 40., y + 54., f, 0., c, p.mover.then_some(ba));
    }
    let (m, yb, o) = ((a + x2) / 2., y + 78., |o| Accion::Musica(p.app.clone(), o));
    if p.ant {
        l.boton_icono("\u{E892}", m - 46., yb, 15., 4, TEXTO, o(Orden::Ant))
    }
    l.caja(
        [m - 17., yb - 17., m + 17., yb + 17.],
        17.,
        if l.encima(&[m - 17., yb - 17., m + 17., yb + 17.]) { 0xffffff } else { TEXTO },
    );
    l.icono(if p.sonando { "\u{E769}" } else { "\u{E768}" }, m, yb, 4, 0x0b0b0b);
    l.zona([m - 17., yb - 17., m + 17., yb + 17.], o(Orden::Alternar));
    if p.sig {
        l.boton_icono("\u{E893}", m + 46., yb, 15., 4, TEXTO, o(Orden::Sig))
    }
    if let Some(s) = p.aleatorio {
        l.boton_icono("\u{E8B1}", m - 90., yb, 14., 4, if s { c } else { GRIS }, o(Orden::Aleatorio(!s)))
    }
    if let Some(s) = p.repetir {
        l.boton_icono(
            if s == 1 { "\u{E8ED}" } else { "\u{E8EE}" },
            m + 90.,
            yb,
            14.,
            4,
            if s > 0 { c } else { GRIS },
            o(Orden::Repetir([2, 0, 1][s.clamp(0, 2) as usize])),
        )
    }
    y += 104.;
    // El volumen de ese mismo programa
    let b = p.nombre.to_lowercase();
    if let Some(g) = v.son.apps.iter().find(|g| g.clave.contains(&b) || g.nombre.to_lowercase().contains(&b)) {
        fila(l, v, x, x2, y, "", Canal::App(g.clave.clone()), "\u{E767}", None, (g.vol, g.mudo, 0.), c);
        y += F
    }
    for q in v.pistas.iter().enumerate().filter(|q| q.0 != i).map(|q| q.1).take(4) {
        let r = [x - 6., y, x2, y + 36.];
        if l.encima(&r) {
            l.caja(r, 8., 0x1c1c1c)
        }
        l.zona(r, Accion::Elegir(q.app.clone()));
        match &q.portada {
            Some(i) => l.imagen(i, [x, y + 5., x + 26., y + 31.], 6.),
            None => l.caja([x, y + 5., x + 26., y + 31.], 6., 0x262626),
        }
        let w = l.texto(&q.titulo, x + 38., y + 18., 250., 1, TEXTO);
        l.texto(&q.nombre, x + 46. + w, y + 18., 100., 0, TENUE);
        l.zona([x2 - 34., y + 3., x2, y + 33.], Accion::Musica(q.app.clone(), Orden::Alternar));
        if let Some(z) = l.zonas.pop() {
            let n = l.zonas.len();
            l.zonas.insert(n - 1, z)
        } // el boton va antes que su fila
        l.icono(if q.sonando { "\u{E769}" } else { "\u{E768}" }, x2 - 17., y + 18., 4, TEXTO);
        y += 38.;
    }
    y + 6.
}
