//! La otra PC: su pantalla, mandar archivos y el portapapeles compartido.
use super::*;

pub(super) fn otra_pc(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let mut y = y0;
    let hay = v.d.remoto != Some(false);
    let c = config::c();
    let c = c.remoto.clone().unwrap_or_default();
    let ver = remoto::VER.lock().unwrap().clone();
    let on = !matches!(ver, Ver::No);
    l.punto(x, y + 16., if hay { VERDE } else { NARANJA });
    l.texto(
        &if hay { remoto::nombre() } else { tf!("{} sin conexión", remoto::nombre()) },
        x + 16.,
        y + 16.,
        150.,
        2,
        TEXTO,
    );
    let mut i = x2;
    if !c.rdp.is_empty() {
        i = l.boton(t("Pantalla grande"), i, y + 16., TEXTO, Accion::Grande)
    }
    i = l.boton(
        if on { t("Apagar") } else { t("Ver su pantalla") },
        i,
        y + 16.,
        if on { ROJO } else { AZUL },
        Accion::VerRemoto(!on),
    );
    if on {
        i = l.boton(t("Ventanas"), i, y + 16., TENUE, Accion::TeclaRemota(9, 8));
        l.boton(t("Inicio"), i, y + 16., TENUE, Accion::TeclaRemota(0x5B, 0));
    }
    y += 36.;
    if on {
        let f = if let Ver::Viva(i) = &ver { i.alto as f32 / i.lado as f32 } else { 9. / 16. };
        let r = [x, y, x2, y + ((x2 - x) * f).min(l.max_h - y - 40.)];
        l.caja(r, 0., 0x050505);
        let m = (x + x2) / 2.;
        match &ver {
            Ver::Viva(i) => {
                l.video(i, r);
                l.zona(r, Accion::Pantalla)
            }
            Ver::Mal(e) => {
                centrado(l, e, m, (r[1] + r[3]) / 2. - 14., 2, TEXTO);
                l.boton(t("Intentar otra vez"), m + 60., (r[1] + r[3]) / 2. + 20., AZUL, Accion::VerRemoto(true));
            }
            _ => centrado(l, t("Conectando…"), m, (r[1] + r[3]) / 2., 2, TENUE),
        }
        if v.chat.foco && matches!(ver, Ver::Viva(_)) {
            l.borde([r[0] - 2., r[1] - 2., r[2] + 2., r[3] + 2.], 2., AZUL)
        }
        let ayuda = if v.chat.foco {
            t("Mouse y teclado van a la otra PC. Haz clic fuera del notch para soltarla: la pantalla se apaga sola")
        } else {
            t("Haz clic en la pantalla para manejarla")
        };
        l.texto(ayuda, x, r[3] + 14., x2 - x, 0, TENUE);
        return r[3] + 30.;
    }
    // Donde se sueltan los archivos
    let r = [x - 4., y, x2 + 4., y + 74.];
    l.caja(r, 14., if l.encima(&r) { 0x1f2a35 } else { 0x171c21 });
    l.borde(r, 14., 0x34495e);
    l.icono("\u{E898}", x + 34., y + 37., 5, AZUL);
    l.texto(&tf!("Arrastra algo aquí y llega a {}", remoto::nombre()), x + 68., y + 27., 360., 2, TEXTO);
    l.texto(
        t("o haz clic para elegirlo · queda en sus Descargas, en la carpeta Notch"),
        x + 68.,
        y + 48.,
        380.,
        0,
        TENUE,
    );
    l.zona(r, Accion::MandarArchivos);
    y += 84.;
    let (si, va) = (remoto::PORTA.load(Relaxed), remoto::PORTA_VA.load(Relaxed));
    l.icono("\u{E8C8}", x + 9., y + 18., 4, if si { TEXTO } else { GRIS });
    l.texto(t("Copiar y pegar compartido"), x + 30., y + 10., 260., 2, TEXTO);
    l.texto(
        match (si, va) {
            (false, _) => t("Apagado"),
            (_, 2) => t("Copias aquí y pegas allá, y al revés: texto y capturas"),
            (_, 1) => t("Conectando…"),
            _ => t("Esperando a la otra PC"),
        },
        x + 30.,
        y + 28.,
        360.,
        0,
        TENUE,
    );
    interruptor(l, x2, y + 18., si, Accion::Portapapeles(!si));
    y += 44.;
    let e = remoto::ENVIOS.lock().unwrap().clone();
    if !e.is_empty() {
        raya(l, x, x2, &mut y)
    }
    for q in e.iter().take(6) {
        let r = [x - 6., y, x2 + 6., y + 34.];
        if l.encima(&r) {
            l.caja(r, 8., 0x1a1a1a)
        }
        let mal = matches!(q.paso, Paso::Mal(_));
        l.icono(
            if q.sale { "\u{E898}" } else { "\u{E896}" },
            x + 9.,
            y + 17.,
            4,
            if mal {
                ROJO
            } else if q.paso == Paso::Listo {
                VERDE
            } else {
                AZUL
            },
        );
        l.boton_icono("\u{E711}", x2 - 8., y + 17., 11., 7, GRIS, Accion::QuitarEnvio(q.id));
        let mut fin = x2 - 26.;
        let dice = match &q.paso {
            Paso::Espera => t("en espera").into(),
            Paso::Va(f, s) => format!("{:.0} % · {} MB/s", f * 100., num(s / 1048576., 1)),
            Paso::Listo => {
                let s = q.cuando.elapsed().as_secs() as i64;
                let s = if s < 60 { t("un momento").into() } else { dur(s / 60 * 60).replace(" 00 s", "") };
                if q.sale { tf!("llegó hace {}", s) } else { tf!("recibido hace {}", s) }
            }
            Paso::Mal(e) => e.clone(),
        };
        if mal {
            fin = l.boton(t("Reintentar"), fin, y + 17., AZUL, Accion::Reenviar(q.id))
        }
        let n = l.texto(&q.nombre, x + 30., y + 17., if mal { 130. } else { 200. }, 1, TEXTO);
        l.derecha(&dice, fin, y + 17., (fin - x - 44. - n).max(20.), 0, if mal { ROJO } else { TENUE });
        if let Paso::Va(f, _) = q.paso {
            l.caja([x + 30., y + 30., x2 - 26., y + 32.], 1., 0x333333);
            l.caja([x + 30., y + 30., x + 30. + (x2 - x - 56.) * f, y + 32.], 1., AZUL)
        }
        if !q.sale {
            l.zona(r, Accion::VerArchivo(q.ruta.clone()))
        }
        y += 35.;
    }
    y += 2.;
    if c.llegan.is_empty() {
        return y + 4.;
    }
    l.texto(t("De allá para acá: clic derecho en el archivo, Enviar a, Notch"), x, y + 14., 350., 0, GRIS);
    l.boton(t("Abrir carpeta"), x2, y + 14., TENUE, Accion::Abrir(c.llegan));
    y + 34.
}
