//! Clics, rueda y barras.
use super::*;

impl App {
    pub(super) fn poner_barra(&mut self, x: f32, suelta: bool) {
        let Some((a, _)) = self.desliza.clone() else { return };
        let f = ((x - self.riel.0) / (self.riel.1 - self.riel.0).max(1.)).clamp(0., 1.);
        match &a {
            Accion::Desliza(c) => {
                sonido::orden(sonido::Orden::Vol(c.clone(), f));
                self.volumen_local(c, f)
            }
            Accion::Buscar(p) if suelta => {
                medios::orden(p, medios::Orden::Ir(f));
                for q in medios::PISTAS.lock().unwrap().iter_mut().filter(|q| q.app == *p) {
                    q.pos = q.dur * f as f64;
                    q.leido = Some(Instant::now())
                }
            }
            Accion::VisorBarra => visor::ir(f),
            Accion::LuzTono => luces::pintar(luces::tono(f), suelta),
            Accion::LuzBrillo => luces::brillo(f, suelta),
            _ => {}
        }
        self.desliza = if suelta { None } else { Some((a, f)) };
        self.sucio = true;
        if suelta {
            self.metas()
        }
    }
    /// Se ve al instante, sin esperar a que Windows conteste.
    pub(super) fn volumen_local(&mut self, c: &Canal, f: f32) {
        let mut s = sonido::S.lock().unwrap();
        match c {
            Canal::General => s.vol = f,
            Canal::Mic => {
                if let Some(m) = &mut s.mic {
                    m.0 = f
                }
            }
            Canal::App(k) => {
                for p in s.apps.iter_mut().filter(|p| p.clave == *k) {
                    p.vol = f
                }
            }
        }
    }
    /// Junta las fotos y los videos del chat, para pasar de una a otra. Si es un adjunto sin mandar, solo esos.
    fn abrir_visor(&mut self, a: &String) {
        let chats = CHATS.lock().unwrap();
        let chat = chats.iter().find(|c| c.id == self.ch.id);
        let mut v: Vec<String> = chat.map_or(vec![], |c| c.mensajes.iter().flat_map(|m| m.archivos.clone()).collect());
        drop(chats);
        if !v.contains(a) {
            v = self.ch.adj.clone()
        }
        v.retain(|x| adjuntos::tipo(x) != adjuntos::Tipo::Otro);
        let i = v.iter().rposition(|x| x == a).unwrap_or(0);
        visor::abrir(v, i, self.l.esc, self.l.max_h, avisar_vivo);
    }
    pub(super) fn cerrar_visor(&mut self) {
        if visor::abierto() {
            visor::cerrar();
            self.l.sin_video()
        }
    }
    pub(super) fn girar(&mut self, pasos: f32) {
        let z = self.l.zonas.iter().find(|(r, _)| self.l.encima(r)).map(|z| z.1.clone());
        if self.abierto && self.tab == Tab::Remoto {
            if let (true, Some(Accion::Pantalla)) = (self.ch.foco, &z) {
                self.raton_remoto(3, 0, (pasos * 120.) as i16)
            }
            return;
        }
        if self.abierto && self.tab == Tab::Pendientes {
            self.pe.sube = (self.pe.sube - pasos * 60.).clamp(0., (self.l.chat.0 - self.l.chat.1).max(0.));
            self.sucio = true;
            return;
        }
        if self.abierto && self.tab == Tab::Chat && visor::abierto() {
            visor::rueda(pasos);
            self.sucio = true;
            return;
        }
        if self.abierto && self.tab == Tab::Chat {
            self.ch.baja = (self.ch.baja + pasos * 60.).clamp(0., (self.l.chat.0 - self.l.chat.1).max(0.));
            self.sucio = true;
            return;
        }
        let c = match z {
            Some(Accion::Desliza(c)) => c,
            _ if !self.abierto || self.tab == Tab::Musica || self.tab == Tab::Sonido => Canal::General,
            _ => return,
        };
        let v = match &c {
            Canal::General => self.son.vol,
            Canal::Mic => self.son.mic.map_or(0., |m| m.0),
            Canal::App(k) => self.son.apps.iter().find(|p| p.clave == *k).map_or(0., |p| p.vol),
        };
        let f = ((v * 100.).round() / 100. + pasos * 0.02).clamp(0., 1.);
        sonido::orden(sonido::Orden::Vol(c.clone(), f));
        self.volumen_local(&c, f);
        if !self.abierto && c == Canal::General {
            sonido::S.lock().unwrap().cambio = Some((Instant::now(), false))
        }
        self.metas();
    }
    pub(super) fn clic(&mut self, x: f32, y: f32) {
        let z = self.l.zonas.iter().find(|(r, _)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).cloned();
        if matches!(self.tab, Tab::Chat | Tab::Pendientes)
            && !matches!(z, Some((_, Accion::Pestana(_) | Accion::Terminal(_) | Accion::Entrar(_))))
        {
            self.tomar_foco()
        }
        let menu = self.ch.menu.take(); // cualquier clic lo cierra, menos dentro de el
        let Some((_, a)) = z else { return self.metas() };
        if a.pide_confirmar() && self.confirma.as_ref().is_none_or(|(c, _)| *c != a) {
            self.confirma = Some((a, Instant::now() + Duration::from_secs(4)));
            return self.metas();
        }
        self.confirma = None;
        match &a {
            Accion::Salir => unsafe {
                chat::cerrar_todos();
                PostQuitMessage(0);
                return;
            },
            Accion::Bajar(n) => {
                self.a_mano.insert(n.clone());
            }
            Accion::Pestana(t) => {
                self.tab = *t;
                self.malas.clear();
                self.cerrar_visor();
                guardar(|j| j["pestana"] = t.clave().into());
                if *t == Tab::Chat {
                    if self.ch.id == 0 {
                        let c = self.ch.cuenta.clone();
                        self.ver_chat(chat::ultimo(&c))
                    }
                    self.ch.baja = 0.;
                    self.ct.abierta = false;
                    self.tomar_foco()
                } else if *t == Tab::Pendientes {
                    self.pe.sube = 0.;
                    self.tomar_foco()
                } else {
                    self.soltar_foco()
                }
                return self.vivo();
            }
            Accion::Musica(p, o) => {
                medios::orden(p, *o);
                if *o == medios::Orden::Alternar {
                    for q in medios::PISTAS.lock().unwrap().iter_mut().filter(|q| q.app == *p) {
                        q.pos = q.ahora();
                        q.leido = Some(Instant::now());
                        q.sonando = !q.sonando
                    }
                }
                return self.metas();
            }
            Accion::Elegir(p) => {
                medios::elegir(p);
                return self.metas();
            }
            Accion::Mudo(c, m) => {
                sonido::orden(sonido::Orden::Mudo(c.clone(), *m));
                return self.metas();
            }
            Accion::Salida(id) => {
                sonido::orden(sonido::Orden::Salida(id.clone()));
                return self.metas();
            }
            Accion::Tiempo(s) => {
                self.alarma = match *s {
                    0 => None,
                    s if s < 0 => self.alarma.map(|a| a + Duration::from_secs(-s as u64)),
                    s => Some(Instant::now() + Duration::from_secs(s as u64)),
                };
                return self.metas();
            }
            Accion::Cuenta(c) => {
                self.ver_chat(chat::ultimo(c));
                return self.metas();
            }
            Accion::NuevoChat => {
                let c = self.ch.cuenta.clone();
                self.ver_chat(chat::nuevo(&c));
                return self.metas();
            }
            Accion::Historial => {
                self.ch.historial = !self.ch.historial;
                self.ch.baja = f32::MAX;
                return self.metas();
            }
            Accion::VerChat(id) => {
                self.tab = Tab::Chat;
                self.ver_chat(*id);
                return self.metas();
            }
            Accion::BorrarChat(id) => {
                chat::borrar(*id);
                if self.ch.id == *id {
                    let c = self.ch.cuenta.clone();
                    self.ver_chat(chat::ultimo(&c));
                    self.ch.historial = true
                }
                return self.metas();
            }
            Accion::Menu(m) => {
                if menu != Some(*m) {
                    self.ch.menu = Some(*m);
                    if *m == panel::Menu::Limites || !chat::INFO.lock().unwrap().contains_key(&self.ch.cuenta) {
                        chat::preparar(self.ch.id, true)
                    }
                }
                return self.metas();
            }
            Accion::Nada => {
                self.ch.menu = menu;
                return self.metas();
            }
            Accion::Modelo(m) => {
                chat::modelo(self.ch.id, m);
                return self.metas();
            }
            Accion::Esfuerzo(e) => {
                chat::esfuerzo(self.ch.id, e);
                return self.metas();
            }
            Accion::Adjuntar => {
                if *PRUEBA {
                    log("elegir archivo")
                } else {
                    adjuntos::elegir(adjuntos::Para::Chat, avisar_vivo)
                }
                return self.metas();
            }
            Accion::QuitarAdjunto(n) => {
                if *n < self.ch.adj.len() {
                    self.ch.adj.remove(*n);
                }
                return self.metas();
            }
            Accion::Enviar | Accion::Anotar | Accion::AgregarCuenta => return self.enviar(),
            Accion::Hecho(id) => {
                pendientes::hecho(*id);
                if self.pe.asigna == Some(*id) {
                    self.pe.asigna = None
                }
                return self.metas();
            }
            Accion::EditarPendiente(id) => {
                if let Some(p) = pendientes::LISTA.lock().unwrap().iter().find(|p| p.id == *id) {
                    self.pe.ed.limpiar();
                    self.pe.ed.poner(&p.texto);
                    self.pe.editando = Some(*id)
                }
                return self.metas();
            }
            Accion::BorrarPendiente(id) => {
                pendientes::borrar(*id);
                if self.pe.editando == Some(*id) {
                    self.pe.editando = None;
                    self.pe.ed.limpiar()
                }
                return self.metas();
            }
            Accion::BorrarHechos => {
                pendientes::borrar_hechos();
                return self.metas();
            }
            Accion::Asignar(id) => {
                self.pe.asigna = if self.pe.asigna == Some(*id) {
                    None
                } else {
                    self.pe.destinos = pendientes::destinos();
                    Some(*id)
                };
                return self.metas();
            }
            Accion::Asigna(id, d) => {
                pendientes::asignar(*id, d);
                self.pe.asigna = None;
                return self.metas();
            }
            Accion::Cuentas => {
                self.ct.abierta = !self.ct.abierta;
                if self.ct.abierta {
                    cuentas::revisar(avisar_vivo)
                }
                return self.metas();
            }
            Accion::ElegirCarpeta => {
                adjuntos::elegir(adjuntos::Para::Carpeta, avisar_vivo);
                return self.metas();
            }
            Accion::QuitarCuenta(n) => {
                if self.ch.cuenta == *n {
                    self.ver_chat(chat::ultimo(chat::PRINCIPAL));
                    self.ct.abierta = true
                }
            }
            Accion::VerRemoto(si) => {
                if *si {
                    remoto::ANCHO.store(((MAX_W - 2. * MARGEN) * self.l.esc) as u32, Relaxed);
                    remoto::encender();
                    self.tomar_foco()
                } else {
                    remoto::apagar();
                    self.l.sin_video();
                    self.soltar_foco()
                }
                return self.metas();
            }
            Accion::TeclaRemota(k, m) => {
                remoto::tecla(*k, *m);
                return self.metas();
            }
            Accion::Grande => {
                self.dentro = false;
                self.poner_abierto(false)
            }
            Accion::MandarArchivos => {
                adjuntos::elegir(adjuntos::Para::Remoto, avisar_vivo);
                return self.metas();
            }
            Accion::Reenviar(id) => {
                remoto::reintentar(*id);
                return self.metas();
            }
            Accion::QuitarEnvio(id) => {
                remoto::quitar(*id);
                return self.metas();
            }
            Accion::Portapapeles(si) => {
                remoto::compartir_copias(*si);
                guardar(|j| j["portapapeles"] = (*si).into());
                return self.metas();
            }
            Accion::Pantalla => return self.metas(),
            Accion::VerArchivo(a) if self.tab == Tab::Chat && adjuntos::tipo(a) != adjuntos::Tipo::Otro => {
                self.abrir_visor(a);
                return self.metas();
            }
            Accion::Visor(visor::Que::Cerrar) => {
                self.cerrar_visor();
                return self.metas();
            }
            Accion::Visor(q) => {
                visor::hacer(*q);
                return self.metas();
            }
            Accion::AbrirAfuera(_) => visor::pausar(),
            Accion::Parar => {
                chat::parar(self.ch.id);
                return self.metas();
            }
            Accion::Permiso(si, siempre) => {
                chat::permiso(self.ch.id, *si, *siempre);
                return self.metas();
            }
            Accion::Opcion(o) => {
                chat::elegir(self.ch.id, o);
                return self.metas();
            }
            Accion::Copiar(n) => {
                let t = CHATS
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|c| c.id == self.ch.id)
                    .and_then(|c| c.mensajes.get(*n).map(|m| m.texto.clone()));
                if let Some(t) = t {
                    editor::copiar(self.hwnd, &t)
                }
                return;
            }
            Accion::Luz(n) => {
                luces::elegir(*n);
                return self.metas();
            }
            Accion::LuzColor(c) => {
                luces::pintar(*c, true);
                return self.metas();
            }
            Accion::LuzMia => {
                luces::mia();
                return self.metas();
            }
            Accion::LuzApagar(si) => {
                luces::apagar(*si);
                return self.metas();
            }
            Accion::Campo
            | Accion::VisorBarra
            | Accion::Desliza(_)
            | Accion::Buscar(_)
            | Accion::LuzTono
            | Accion::LuzBrillo => {
                return self.metas();
            }
            _ => {}
        }
        self.metas();
        std::thread::spawn(move || {
            let r = acciones::hacer(a.clone());
            if let Err(e) = &r {
                log(&format!("{a:?}: {e}"))
            }
            match r {
                Ok(t) if t.is_empty() => {}
                Ok(t) => RESPUESTAS.lock().unwrap().push(Novedad::bien(t, "")),
                Err(e) => RESPUESTAS
                    .lock()
                    .unwrap()
                    .push(Novedad::mal(t("No se pudo"), e.lines().next().unwrap_or("").to_string())),
            }
            proyectos::refrescar();
            avisar();
        });
    }
    /// 0 mover, 1 apretar, 2 soltar, 3 rueda. El lugar se manda como fraccion de la pantalla, asi no importa su tamaño.
    pub(super) fn raton_remoto(&mut self, tipo: u8, boton: u8, rueda: i16) {
        let (Some((r, _)), Some((x, y))) = (self.l.zonas.iter().find(|z| z.1 == Accion::Pantalla), self.l.raton) else {
            return;
        };
        let f = |a: f32, i: f32, j: f32| (((a - i) / (j - i)).clamp(0., 1.) * 65535.) as u16;
        remoto::mouse(tipo, boton, mods(), (f(x, r[0], r[2]), f(y, r[1], r[3])), rueda);
        self.movido = Instant::now();
    }
    /// Apreta o suelta un boton del mouse sobre la pantalla de la otra PC.
    pub(super) fn clic_remoto(&mut self, boton: u8, baja: bool, p: (f32, f32)) -> bool {
        self.l.raton = Some(p);
        if baja {
            if !self.abierto
                || !self.l.zonas.iter().find(|(r, _)| self.l.encima(r)).is_some_and(|z| z.1 == Accion::Pantalla)
            {
                return false;
            }
            self.tomar_foco();
            self.raton_remoto(1, boton, 0);
            self.tira = Some(boton);
            unsafe {
                SetCapture(self.hwnd);
            }
        } else {
            if self.tira != Some(boton) {
                return false;
            }
            self.tira = None;
            self.raton_remoto(2, boton, 0);
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        true
    }
}
