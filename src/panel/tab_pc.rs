//! Esta PC: medidas, temporizador, luces, y las opciones del notch.
use super::*;

pub(super) fn pc(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let (p, mut y) = (v.pc, y0);
    let mut linea = |l: &mut Lienzo, n: &str, f: f32, dice: String, lleno: f32| {
        l.texto(n, x, y + 14., 90., 2, TEXTO);
        l.barra(x + 90., x2 - 160., y + 14., f, 0., if f > lleno { NARANJA } else { VERDE }, None);
        l.derecha(&dice, x2, y + 14., 150., 0, TENUE);
        y += 28.;
    };
    // Mientras llega la primera medida se guarda el lugar: si no, los botones de abajo se mueven justo al hacer clic
    if p.ram.1 == 0. {
        for n in [t("Procesador"), t("Memoria")].into_iter().chain(crate::pc::TARJETA.then(|| t("Tarjeta"))) {
            linea(l, n, 0., "…".into(), 1.)
        }
        for c in crate::pc::DISCOS.iter() {
            linea(l, &tf!("Disco {}", c), 0., "…".into(), 1.)
        }
    } else {
        linea(l, t("Procesador"), p.cpu, format!("{:.0} %", p.cpu * 100.), 0.9);
        linea(
            l,
            t("Memoria"),
            p.ram.0 / p.ram.1.max(1.),
            tf!("{} de {} GB", num(p.ram.0 as f64, 1), num(p.ram.1 as f64, 0)),
            0.88,
        );
        if let Some((u, g, a, b)) = p.gpu {
            linea(
                l,
                t("Tarjeta"),
                u,
                format!("{:.0} % · {g} °C · {}", u * 100., tf!("{} de {} GB", num(a as f64, 1), num(b as f64, 0))),
                0.97,
            )
        }
        for (c, a, b) in &p.discos {
            linea(l, &tf!("Disco {}", c), 1. - a / b.max(1.), tf!("{} GB libres", num(*a as f64, 0)), 0.93)
        }
    }
    y += 4.;
    raya(l, x, x2, &mut y);
    l.icono("\u{E916}", x + 8., y + 16., 4, if v.alarma.is_some() { NARANJA } else { TEXTO });
    if let Some(f) = v.alarma {
        l.texto(
            &reloj(f.saturating_duration_since(Instant::now()).as_secs_f64().ceil()),
            x + 26.,
            y + 16.,
            90.,
            3,
            NARANJA,
        );
        let i = l.boton(t("Quitar"), x2, y + 16., ROJO, Accion::Tiempo(0));
        l.boton(t("+5 min"), i, y + 16., TENUE, Accion::Tiempo(-300));
    } else {
        l.texto(t("Temporizador"), x + 26., y + 16., 120., 2, TEXTO);
        let mut i = x2;
        for m in [60, 25, 15, 5] {
            i = l.boton(&format!("{m} min"), i, y + 16., AZUL, Accion::Tiempo(m * 60))
        }
    }
    y += F;
    raya(l, x, x2, &mut y);
    if !crate::luces::activas().is_empty() {
        y = luces(l, x, x2, y);
        raya(l, x, x2, &mut y)
    }
    let si = acciones::inicia_solo();
    l.icono("\u{E713}", x + 8., y + 16., 4, TEXTO);
    interruptor(l, x + 64., y + 16., si, Accion::Inicio(!si));
    l.texto(t("Abrir al iniciar Windows"), x + 74., y + 16., 200., 0, TENUE);
    let seguro = v.conf.as_ref().is_some_and(|c| c.0 == Accion::Salir);
    let i = l.boton(
        if seguro { t("¿Seguro?") } else { t("Salir") },
        x2,
        y + 16.,
        if seguro { NARANJA } else { TENUE },
        Accion::Salir,
    );
    l.boton(t("Configurar"), i, y + 16., AZUL, Accion::Configurar);
    y + F + 8.
}

pub(super) fn luces(l: &mut Lienzo, x: f32, x2: f32, mut y: f32) -> f32 {
    use crate::luces::*;
    let q = L.lock().unwrap().clone();
    l.icono("\u{EA80}", x + 8., y + 16., 4, if q.apagadas { TENUE } else { TEXTO });
    let mut i = x + 26. + l.texto(t("Luces"), x + 26., y + 16., 80., 2, TEXTO) + 14.;
    // Con una sola pieza no hay nada que elegir
    let hay = Some(activas()).filter(|v| v.len() > 1).unwrap_or_default();
    for n in hay.iter().take(1).map(|_| 0).chain(hay.iter().map(|i| i + 1)) {
        let pieza = if n == 0 { t("Todas") } else { pieza(n - 1) };
        let w = l.medir(pieza, 90., 0) + 18.;
        let (r, ya) = ([i, y + 4., i + w, y + 28.], q.cual as usize == n);
        if ya {
            l.caja(r, 12., 0x3a3a3a)
        } else if l.encima(&r) {
            l.caja(r, 12., 0x232323)
        }
        l.texto(
            pieza,
            i + 9.,
            y + 16.,
            w,
            0,
            if n > 0 && !q.mal[n - 1].is_empty() {
                NARANJA
            } else if ya {
                TEXTO
            } else {
                TENUE
            },
        );
        l.zona(r, Accion::Luz(n as u8));
        i += w + 2.;
    }
    if q.apagadas {
        l.boton(t("Encender"), x2, y + 16., VERDE, Accion::LuzApagar(false));
    } else {
        l.boton(t("Apagar"), x2, y + 16., TENUE, Accion::LuzApagar(true));
    }
    y += F + 4.;
    let ya = q.actual();
    let mut i = x;
    for c in FIJOS.iter().chain(&q.mias).copied() {
        let r = [i, y + 2., i + 24., y + 26.];
        if ya == Some(c) {
            l.caja([r[0] - 3., r[1] - 3., r[2] + 3., r[3] + 3.], 15., 0xf4f4f4);
            l.caja([r[0] - 1.5, r[1] - 1.5, r[2] + 1.5, r[3] + 1.5], 13.5, 0)
        } else if l.encima(&r) {
            l.borde([r[0] - 2., r[1] - 2., r[2] + 2., r[3] + 2.], 14., 0x8a8a8a)
        }
        l.caja(r, 12., if q.apagadas { mezcla(c, 0, 0.65) } else { c });
        l.zona(r, Accion::LuzColor(c));
        i += 32.;
    }
    if let Some(c) = ya.filter(|c| !FIJOS.contains(c)) {
        l.boton_icono(
            if q.mias.contains(&c) { "\u{E74D}" } else { "\u{E710}" },
            i + 12.,
            y + 14.,
            12.,
            7,
            TENUE,
            Accion::LuzMia,
        )
    }
    y += 34.;
    // Arcoiris para cualquier otro color, y el brillo
    let m = x + (x2 - x) * 0.6;
    let (r, n) = ([x, y + 2., m, y + 24.], 60);
    l.caja([x, y + 8., x + 10., y + 18.], 5., tono(0.));
    l.caja([m - 10., y + 8., m, y + 18.], 5., tono(1.));
    let paso = (m - x - 10.) / n as f32;
    for k in 0..n {
        let a = x + 5. + k as f32 * paso;
        l.caja([a, y + 8., a + paso + 0.6, y + 18.], 0., tono((a + paso / 2. - x) / (m - x)))
    }
    if let Some(c) = ya.filter(|c| *c != 0xffffff) {
        let p = (x + (m - x) * de_tono(c)).clamp(x + 7., m - 7.);
        l.caja([p - 9., y + 4., p + 9., y + 22.], 9., 0xf4f4f4);
        l.caja([p - 7., y + 6., p + 7., y + 20.], 7., c)
    }
    l.zona(r, Accion::LuzTono);
    l.icono("\u{E706}", m + 24., y + 13., 4, TENUE);
    l.barra(m + 42., x2, y + 13., q.brillo, 0., TEXTO, Some(Accion::LuzBrillo));
    y += 32.;
    for (i, m) in q.mal.iter().enumerate().filter(|p| !p.1.is_empty()) {
        l.texto(&format!("{}: {m}", pieza(i)), x, y + 6., x2 - x, 0, NARANJA);
        y += 20.
    }
    y + 2.
}
