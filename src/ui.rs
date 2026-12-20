//! El panel en celdas (como rola o vato), que disco pinta en pixeles: arriba
//! el wallpaper y el look de ahora, abajo dos columnas (Apariencia; Sistema y
//! Tus compus) y la fila de herramientas. También las páginas: la de looks y
//! las de cada submenú (visualizador, grabador, teclado…), que antes eran jale.
//! Junto con las celdas sale dónde cae cada cosa, para el mouse.

use crate::estado::{Entrada, Estado, LookInfo, Renglon, Seccion, Sub, Tipo, columnas, herramientas};
use crate::help::{self, Help, Ink};
use disco::look::Look;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::widgets::Widget;

/// Ancho del panel, en celdas.
pub const W: u16 = 92;
/// Alto de la cabecera (wallpaper y look), sin el borde.
const HEAD: u16 = 6;
/// Ancho de la miniatura del wallpaper.
pub const THUMB_W: u16 = 26;
const COL_W: u16 = (W - 6) / 2;
const COL_X: [u16; 2] = [2, 2 + COL_W + 2];
/// Ancho de una página a una sola columna.
const FULL_W: u16 = W - 4;
/// Renglones mínimos de la página de apariencia.
const LOOKS_ROWS: usize = 9;
/// La página de apariencia: tres columnas (diseño, paleta, uso y combinaciones).
const AP_W: u16 = 28;
const AP_X: [u16; 3] = [2, 2 + AP_W + 2, 2 + 2 * (AP_W + 2)];

const TECLAS: &[(&str, &str, &str)] = &[
    ("↑ ↓ ← →", "elegir (o h j k l, o pasar el ratón)", "pick (or h j k l, or hover)"),
    ("enter", "abrir; en un valor, cambiarlo con ← → (o clic)", "open; on a value, change it with ← → (or click)"),
    ("g  G", "a los extremos (o inicio y fin) · re pág y av pág", "to the ends (or home and end) · page up and down"),
    ("tab", "la otra columna", "the other column"),
    ("rueda|wheel", "encima de un valor, lo cambia", "over a value, changes it"),
    ("esc", "dejar el valor, regresar o cerrar (o clic derecho)", "leave the value, go back or close (or right click)"),
    ("?  F1", "esta ayuda", "this help"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zona {
    Col(usize),
    Herr,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pagina {
    Panel,
    Looks,
    Sub,
}

/// Un renglón: del panel (columna, índice) o de la página abierta (índice).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Donde {
    Panel(usize, usize),
    Sub(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Renglon(Donde),
    Menos(Donde),
    Mas(Donde),
    /// un botón (entrada, cuál)
    Boton(usize, usize),
    Herr(usize),
    /// la página de apariencia: (columna, índice)
    Ap(usize, usize),
    Volver,
}

pub struct Area {
    pub r: Rect,
    pub hit: Hit,
}

pub struct Ui {
    pub help: Help,
    pub estado: Estado,
    pub looks: Vec<LookInfo>,
    pub pagina: Pagina,
    pub zona: Zona,
    pub idx: usize,
    /// la página de apariencia: la columna elegida y lo elegido en cada una
    pub ap_col: usize,
    pub ap_idx: [usize; 3],
    pub paletas: Vec<LookInfo>,
    pub usos: Vec<(String, String)>,
    pub combos: Vec<(String, String)>,
    /// la página de un submenú, y el renglón elegido en ella
    pub sub: Option<Sub>,
    pub sub_idx: usize,
    /// en un renglón de botones: cuál está marcado
    pub boton: usize,
    /// cambiando el valor del renglón elegido con ←→ (se entra con Enter)
    pub editando: bool,
}

/// Los renglones elegibles de una columna, en orden.
pub fn renglones(cols: &[Vec<Seccion>; 2], c: usize) -> Vec<&Renglon> {
    cols[c].iter().flat_map(|s| s.renglones.iter()).collect()
}

fn alto_columna(secs: &[Seccion]) -> u16 {
    secs.iter().map(|s| s.renglones.len() as u16 + 2).sum::<u16>().saturating_sub(1)
}

/// El alto del cuerpo (lo mismo en todas las páginas, para que el panel no
/// brinque), salvo que una página no quepa ni en dos columnas (maceta): crece.
fn alto_cuerpo(cols: &[Vec<Seccion>; 2], sub: Option<&Sub>) -> u16 {
    let base = alto_columna(&cols[0]).max(alto_columna(&cols[1])).max(LOOKS_ROWS as u16 + 2);
    let Some(sub) = sub else { return base };
    let mut filas = base as usize - 1;
    while dos_columnas(sub, filas) && alto_entradas(&sub.entradas[corte(sub, filas)..], true) > filas {
        filas += 1;
    }
    filas as u16 + 1
}

/// En una página a dos columnas: el índice de la primera entrada de la segunda.
pub fn corte(sub: &Sub, filas: usize) -> usize {
    let mut y = 0;
    for (i, e) in sub.entradas.iter().enumerate() {
        y += alto_entradas(std::slice::from_ref(e), true);
        if y > filas {
            return i;
        }
    }
    sub.entradas.len()
}

fn alto(e: &Estado, sub: Option<&Sub>) -> u16 {
    // borde, cabecera, línea, aire, cuerpo, aire, herramientas, borde
    1 + HEAD + 1 + 1 + alto_cuerpo(&columnas(e), sub) + 1 + 1 + 1
}

/// Cuántos renglones caben en una columna de una página (debajo del título).
pub fn renglones_pagina(e: &Estado, sub: Option<&Sub>) -> usize {
    (alto_cuerpo(&columnas(e), sub) - 1) as usize
}

/// ¿La página va a dos columnas? (si no cabe en una)
pub fn dos_columnas(sub: &Sub, filas: usize) -> bool {
    alto_entradas(&sub.entradas, false) > filas
}

/// Renglones que ocupan las entradas (los botones, a media columna, van en dos).
fn alto_entradas(es: &[Entrada], angosto: bool) -> usize {
    es.iter().map(|e| if angosto && matches!(e, Entrada::Botones { opts, .. } if opts.len() > 1) { 2 } else { 1 }).sum()
}

fn trunc(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w {
        s.to_string()
    } else if w == 0 {
        String::new()
    } else {
        format!("{}…", s.chars().take(w - 1).collect::<String>())
    }
}

fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, st: Style) -> u16 {
    let (nx, _) = buf.set_stringn(x, y, s, (buf.area.right().saturating_sub(x)) as usize, st);
    nx
}

impl Ui {
    fn l<'a>(&self, a: &'a str, b: &'a str) -> &'a str {
        if self.estado.es() { a } else { b }
    }

    fn ayuda(&self) -> &str {
        if self.editando {
            return self.l("←→ cambiar el valor · Enter o Esc listo", "←→ change the value · Enter or Esc done");
        }
        match self.pagina {
            Pagina::Panel => self.l("↑↓←→ elegir · Enter abrir o cambiar · Esc cerrar", "↑↓←→ move · Enter open or change · Esc close"),
            _ => self.l("↑↓←→ elegir · Enter abrir o cambiar · Esc volver", "↑↓←→ move · Enter open or change · Esc back"),
        }
    }

    /// Las celdas, las zonas para el mouse y dónde va la miniatura.
    pub fn render(&self, look: &Look) -> (Buffer, Vec<Area>, Rect) {
        let t = look.theme;
        let cols = columnas(&self.estado);
        let h = alto(&self.estado, self.sub.as_ref());
        let area = Rect::new(0, 0, W, h);
        let mut buf = Buffer::empty(area);
        buf.set_style(area, Style::new().bg(t.base).fg(t.fg));
        let maquina = self.estado.get("maquina").unwrap_or("discada").to_string();
        look.block(false)
            .title(format!(" discada · {maquina} ").fg(t.muted))
            .title_bottom(format!(" {} ", self.ayuda()).fg(if self.editando { t.accent } else { t.muted }))
            .title_bottom(ratatui::text::Line::from(format!(" {} ", if self.help.open { self.l("esc cerrar", "esc close") } else { self.l("? ayuda", "? help") }).fg(t.muted)).right_aligned())
            .render(area, &mut buf);
        let mut areas = Vec::new();
        let muted = Style::new().fg(t.muted);

        // ── cabecera: el wallpaper y el look ──
        let thumb = Rect::new(2, 1, THUMB_W, HEAD);
        let x0 = 2 + THUMB_W + 3;
        let ancho = (W - x0 - 2) as usize;
        let actual = self.estado.get("look").unwrap_or("?");
        let info = self.looks.iter().find(|l| l.nombre == actual);
        put(&mut buf, x0, 2, &look.tx(self.l("diseño · paleta · uso", "design · palette · use")), muted);
        // el diseño, y junto la paleta y la forma de uso (si no son las de siempre)
        let mut linea = actual.to_string();
        if let Some(p) = self.estado.get("paleta").filter(|p| *p != "look") {
            linea.push_str(&format!(" · {p}"));
        }
        if let Some(u) = self.estado.get("uso") {
            linea.push_str(&format!(" · {u}"));
        }
        put(&mut buf, x0, 3, &trunc(&linea, ancho.saturating_sub(12)), Style::new().fg(t.primary).add_modifier(Modifier::BOLD));
        if let Some(i) = info {
            put(&mut buf, x0, 4, &trunc(&i.about, ancho), muted);
            let mut x = x0;
            for c in i.muestra.iter().take(7) {
                buf.set_string(x, 6, "  ", Style::new().bg(Color::Rgb(c.0, c.1, c.2)));
                x += 2;
            }
            if i.muestra.is_empty() {
                put(&mut buf, x0, 6, self.l("colores del wallpaper", "colors from the wallpaper"), muted);
            }
        }
        let cambiar = format!("{} ›", self.l("cambiar", "change"));
        let cx = W - 3 - cambiar.chars().count() as u16;
        put(&mut buf, cx, 3, &cambiar, Style::new().fg(t.accent));
        areas.push(Area { r: Rect::new(cx, 3, cambiar.chars().count() as u16, 1), hit: Hit::Renglon(Donde::Panel(0, 0)) });

        // la línea bajo la cabecera, unida al borde si el look tiene
        let set = look.border_set();
        let y_line = 1 + HEAD;
        let bst = Style::new().fg(t.border);
        buf.set_string(1, y_line, set.horizontal_top.repeat((W - 2) as usize), bst);
        if !set.vertical_left.trim().is_empty() {
            let (izq, der) = match set.vertical_left {
                "┃" => ("┣", "┫"),
                "║" => ("╠", "╣"),
                _ => ("├", "┤"),
            };
            buf.set_string(0, y_line, izq, bst);
            buf.set_string(W - 1, y_line, der, bst);
        }

        let y_body = y_line + 2;
        match self.pagina {
            Pagina::Panel => self.cuerpo(&mut buf, &mut areas, look, &cols, y_body),
            Pagina::Looks => self.pagina_looks(&mut buf, &mut areas, look, y_body),
            Pagina::Sub => self.pagina_sub(&mut buf, &mut areas, look, y_body),
        }

        // ── herramientas ──
        let y_herr = y_body + alto_cuerpo(&cols, self.sub.as_ref()) + 1;
        let mut x = 2;
        for (i, (nombre, _)) in herramientas(&self.estado).iter().enumerate() {
            let txt = format!(" {} ", look.tx(nombre));
            let w = txt.chars().count() as u16;
            let elegido = self.pagina == Pagina::Panel && self.zona == Zona::Herr && self.idx == i;
            let st = if elegido { look.sel(true).0 } else { Style::new().fg(t.fg).bg(t.hl) };
            put(&mut buf, x, y_herr, &txt, st);
            areas.push(Area { r: Rect::new(x, y_herr, w, 1), hit: Hit::Herr(i) });
            x += w + 1;
        }
        if self.help.open {
            // en medio del cuerpo: la miniatura se pinta encima de las celdas
            let keys = help::rows(TECLAS, self.estado.es());
            let (kw, kh) = help::fit(&keys, W - 10, h.saturating_sub(y_line + 4));
            let r = Rect::new((W - kw - 4) / 2, y_line + 1 + (h - y_line - 2).saturating_sub(kh + 2) / 2, kw + 4, kh + 2);
            let ink = Ink { key: Style::new().fg(t.primary).add_modifier(Modifier::BOLD), text: Style::new().fg(t.fg), dim: Style::new().fg(t.muted) };
            let marco = look.block(true).title(format!(" {} ", look.tx(self.l("teclas", "keys"))).fg(t.primary).add_modifier(Modifier::BOLD)).style(Style::new().bg(t.base).fg(t.fg));
            self.help.boxed(&mut buf, r, marco, &keys, ink);
            areas.clear();
        }
        (buf, areas, thumb)
    }

    fn titulo(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, y: u16, titulo: &str, nota: &str) {
        let t = look.theme;
        let nx = put(buf, COL_X[0], y, &titulo.to_uppercase(), Style::new().fg(t.accent).add_modifier(Modifier::BOLD));
        let volver = format!("‹ {}", self.l("volver", "back"));
        let vw = volver.chars().count() as u16;
        let vx = W - 3 - vw;
        if !nota.is_empty() {
            put(buf, nx + 3, y, &trunc(nota, vx.saturating_sub(nx + 5) as usize), Style::new().fg(t.muted));
        }
        put(buf, vx, y, &volver, Style::new().fg(t.muted));
        areas.push(Area { r: Rect::new(vx, y, vw, 1), hit: Hit::Volver });
    }

    fn cuerpo(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, cols: &[Vec<Seccion>; 2], y0: u16) {
        let t = look.theme;
        for (c, secs) in cols.iter().enumerate() {
            let x0 = COL_X[c];
            let mut y = y0;
            let mut i = 0;
            for (k, s) in secs.iter().enumerate() {
                if k > 0 {
                    y += 1;
                }
                put(buf, x0, y, &s.titulo.to_uppercase(), Style::new().fg(t.accent).add_modifier(Modifier::BOLD));
                y += 1;
                for r in &s.renglones {
                    let elegido = self.zona == Zona::Col(c) && self.idx == i;
                    self.renglon(buf, areas, look, r, Donde::Panel(c, i), x0, y, COL_W, elegido);
                    y += 1;
                    i += 1;
                }
            }
        }
    }

    /// Un renglón (opción, barra, interruptor o algo que se abre) de `w` celdas.
    #[allow(clippy::too_many_arguments)]
    fn renglon(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, r: &Renglon, donde: Donde, x0: u16, y: u16, w: u16, elegido: bool) {
        let t = look.theme;
        let (sel_st, marca) = look.sel(true);
        let fila = Rect::new(x0, y, w, 1);
        let mut nombre_st = Style::new().fg(t.fg);
        if elegido {
            buf.set_style(fila, sel_st);
            nombre_st = sel_st;
            put(buf, x0, y, marca, sel_st);
        }
        put(buf, x0 + 2, y, &look.tx(&r.nombre), nombre_st);
        areas.push(Area { r: fila, hit: Hit::Renglon(donde) });
        let fin = x0 + w - 1;
        let editando = elegido && self.editando;
        let val_st = if editando { negativo(look).add_modifier(Modifier::BOLD) } else if elegido { sel_st } else { Style::new().fg(t.fg) };
        let flecha = if editando { sel_st.add_modifier(Modifier::BOLD) } else { Style::new().fg(if elegido { t.accent } else { t.muted }) };
        let (izq, der) = if editando { ("◂", "▸") } else { ("‹", "›") };
        match &r.tipo {
            Tipo::Opcion { opts, cur } => {
                let txt = trunc(&opts.get(*cur).map(|o| o.1.clone()).unwrap_or_default(), (w / 2) as usize);
                let tw = txt.chars().count() as u16;
                let xs = fin - tw - 3;
                put(buf, xs - 1, y, izq, flecha);
                put(buf, xs, y, &format!(" {txt} "), val_st);
                put(buf, fin - 1, y, der, flecha);
                areas.push(Area { r: Rect::new(xs - 2, y, 3, 1), hit: Hit::Menos(donde) });
                areas.push(Area { r: Rect::new(fin - 2, y, 3, 1), hit: Hit::Mas(donde) });
            }
            Tipo::Barra { min, max, cur } => {
                let frac = (*cur - *min) as f64 / (*max - *min).max(1) as f64;
                let (lleno, resto) = look.bar(frac, 10);
                let num = if *cur > 0 { format!("+{cur}") } else { cur.to_string() };
                let xs = fin - 10 - 2 - 4;
                put(buf, xs - 1, y, izq, flecha);
                let nx = put(buf, xs + 1, y, &lleno, Style::new().fg(t.primary));
                put(buf, nx, y, &resto, Style::new().fg(t.border));
                put(buf, xs + 11, y, &format!(" {num:>2} "), val_st);
                put(buf, fin - 1, y, der, flecha);
                areas.push(Area { r: Rect::new(xs - 2, y, 3, 1), hit: Hit::Menos(donde) });
                areas.push(Area { r: Rect::new(fin - 2, y, 3, 1), hit: Hit::Mas(donde) });
            }
            Tipo::Interruptor(on) => {
                let (txt, st) = if *on {
                    (format!("● {}", self.l("sí", "on")), Style::new().fg(t.green).add_modifier(Modifier::BOLD))
                } else {
                    (format!("○ {}", self.l("no", "off")), Style::new().fg(t.muted))
                };
                let tw = txt.chars().count() as u16;
                put(buf, fin - tw, y, &txt, if elegido { sel_st } else { st });
            }
            Tipo::Abre(_) => {
                // lo que deje el nombre (que no se le encime)
                let libre = (w as usize).saturating_sub(r.nombre.chars().count() + 7).min((w / 2) as usize);
                let txt = trunc(&r.valor, libre);
                let tw = txt.chars().count() as u16;
                put(buf, fin - tw - 2, y, &txt, if elegido { sel_st } else { Style::new().fg(t.muted) });
                put(buf, fin - 1, y, "›", flecha);
            }
        }
    }

    /// Lo de la tercera columna: las formas de uso, las combinaciones y
    /// «guardar la de ahora». (qué es, nombre, descripción)
    pub fn col_uso(&self) -> Vec<(ApCosa, String, String)> {
        let mut v: Vec<(ApCosa, String, String)> = self.usos.iter().map(|(n, d)| (ApCosa::Uso, n.clone(), d.clone())).collect();
        v.extend(self.combos.iter().map(|(n, d)| (ApCosa::Combo, n.clone(), d.clone())));
        v.push((ApCosa::Guardar, self.l("＋ guardar la de ahora", "＋ save the current one").into(), self.l("diseño · paleta · uso, con nombre", "design · palette · use, named").into()));
        v
    }

    /// Cuántas hay en la columna `c` de la página de apariencia.
    pub fn ap_len(&self, c: usize) -> usize {
        match c {
            0 => self.looks.len(),
            1 => self.paletas.len(),
            _ => self.col_uso().len(),
        }
    }

    /// La página de apariencia: diseño | paleta | forma de uso y combinaciones.
    /// Arriba, lo que dice lo elegido.
    fn pagina_looks(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, y0: u16) {
        let t = look.theme;
        let usos = self.col_uso();
        let i = self.ap_idx[self.ap_col];
        let nota = match self.ap_col {
            0 => self.looks.get(i).map(|l| l.about.clone()),
            1 => self.paletas.get(i).map(|l| l.about.clone()),
            _ => usos.get(i).map(|u| u.2.clone()),
        }
        .unwrap_or_default();
        self.titulo(buf, areas, look, y0, self.l("apariencia", "appearance"), &nota);
        let (sel_st, marca) = look.sel(true);
        let filas = renglones_pagina(&self.estado, self.sub.as_ref()).saturating_sub(2).max(3);
        let actual = |k: &str| self.estado.get(k).unwrap_or("").to_string();
        let cabezas = [self.l("diseño", "design"), self.l("paleta", "palette"), self.l("uso · combinaciones", "use · combinations")];
        for c in 0..3 {
            let x0 = AP_X[c];
            let activa = c == self.ap_col;
            put(buf, x0, y0 + 1, &look.tx(cabezas[c]), Style::new().fg(if activa { t.primary } else { t.muted }).add_modifier(Modifier::BOLD));
            let mut renglones: Vec<Fila> = Vec::new();
            match c {
                0 => renglones.extend(self.looks.iter().map(|l| (l.nombre.clone(), l.nombre == actual("look"), l.muestra.clone()))),
                1 => renglones.extend(self.paletas.iter().map(|l| {
                    let nombre = if l.nombre == "look" { self.l("la de cada diseño", "each design's own").to_string() } else { l.nombre.clone() };
                    (nombre, l.nombre == actual("paleta"), l.muestra.clone())
                })),
                _ => renglones.extend(usos.iter().map(|(k, n, _)| {
                    let es = match k {
                        ApCosa::Uso => *n == actual("uso"),
                        ApCosa::Combo => *n == actual("combo"),
                        ApCosa::Guardar => false,
                    };
                    (n.clone(), es, Vec::new())
                })),
            }
            let sel = self.ap_idx[c];
            // si no caben, la ventana sigue a lo elegido
            let desde = sel.saturating_sub(filas.saturating_sub(1)).min(renglones.len().saturating_sub(filas));
            for (k, (nombre, es_actual, muestra)) in renglones.iter().enumerate().skip(desde).take(filas) {
                let y = y0 + 2 + (k - desde) as u16;
                let fila = Rect::new(x0, y, AP_W, 1);
                let elegido = activa && k == sel;
                let mut st = Style::new().fg(t.fg);
                if elegido {
                    buf.set_style(fila, sel_st);
                    st = sel_st;
                    put(buf, x0, y, marca, sel_st);
                } else if k == sel {
                    // lo elegido en las otras columnas: tenue
                    put(buf, x0, y, "›", Style::new().fg(t.muted));
                }
                if *es_actual {
                    put(buf, x0 + 1, y, "●", Style::new().fg(t.primary));
                }
                let combo = c == 2 && k >= self.usos.len() && k + 1 < renglones.len();
                let txt = if combo { format!("󰉦 {nombre}") } else { nombre.clone() };
                let ancho = if muestra.is_empty() { AP_W as usize - 3 } else { AP_W as usize - 12 };
                put(buf, x0 + 3, y, &trunc(&txt, ancho), st.add_modifier(Modifier::BOLD));
                for (m, col) in muestra.iter().take(7).enumerate() {
                    buf.set_string(x0 + AP_W - 8 + m as u16, y, " ", Style::new().bg(Color::Rgb(col.0, col.1, col.2)));
                }
                areas.push(Area { r: fila, hit: Hit::Ap(c, k) });
            }
            // en qué parte de la columna vas
            let n = format!("{}/{}", (sel + 1).min(renglones.len()), renglones.len());
            put(buf, x0 + AP_W - 1 - n.chars().count() as u16, y0 + 1, &n, Style::new().fg(t.muted));
        }
    }

    /// La página de un submenú: a una columna si cabe, si no a dos.
    fn pagina_sub(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, y0: u16) {
        let Some(sub) = &self.sub else { return };
        self.titulo(buf, areas, look, y0, &sub.titulo, &sub.nota);
        let filas = renglones_pagina(&self.estado, self.sub.as_ref());
        let dos = dos_columnas(sub, filas);
        let w = if dos { COL_W } else { FULL_W };
        let (mut c, mut y) = (0usize, y0 + 1);
        for (i, e) in sub.entradas.iter().enumerate() {
            let alto = alto_entradas(std::slice::from_ref(e), dos) as u16;
            if dos && c == 0 && y + alto > y0 + 1 + filas as u16 {
                c = 1;
                y = y0 + 1;
            }
            self.entrada(buf, areas, look, e, i, COL_X[c], y, w);
            y += alto;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn entrada(&self, buf: &mut Buffer, areas: &mut Vec<Area>, look: &Look, e: &Entrada, i: usize, x0: u16, y: u16, w: u16) {
        let t = look.theme;
        let elegido = i == self.sub_idx;
        let (sel_st, marca) = look.sel(true);
        match e {
            Entrada::R(r) => self.renglon(buf, areas, look, r, Donde::Sub(i), x0, y, w, elegido),
            Entrada::Elige { etiqueta, actual, .. } => {
                let fila = Rect::new(x0, y, w, 1);
                let mut st = Style::new().fg(t.fg);
                if elegido {
                    buf.set_style(fila, sel_st);
                    st = sel_st;
                    put(buf, x0, y, marca, sel_st);
                }
                let (bola, bst) = if *actual { ("●", Style::new().fg(t.primary).add_modifier(Modifier::BOLD)) } else { ("○", Style::new().fg(t.muted)) };
                put(buf, x0 + 2, y, bola, if elegido { sel_st } else { bst });
                put(buf, x0 + 4, y, &trunc(etiqueta, (w - 5) as usize), if *actual && !elegido { st.add_modifier(Modifier::BOLD) } else { st });
                areas.push(Area { r: fila, hit: Hit::Renglon(Donde::Sub(i)) });
            }
            Entrada::Botones { nombre, opts, .. } => {
                let un_boton = opts.len() == 1;
                let fila = Rect::new(x0, y, w, 1);
                let mut st = Style::new().fg(t.fg);
                if elegido {
                    buf.set_style(fila, sel_st);
                    st = sel_st;
                    put(buf, x0, y, marca, sel_st);
                }
                areas.push(Area { r: fila, hit: Hit::Renglon(Donde::Sub(i)) });
                if un_boton {
                    put(buf, x0 + 2, y, &look.tx(nombre), st);
                    put(buf, x0 + w - 2, y, "›", Style::new().fg(if elegido { t.accent } else { t.muted }));
                    return;
                }
                put(buf, x0 + 2, y, &look.tx(nombre), st);
                // los botones a la derecha, o abajo si no caben
                let total: u16 = opts.iter().map(|(_, l)| l.chars().count() as u16 + 3).sum();
                let (mut bx, by) = if total + 4 + nombre.chars().count() as u16 <= w { (x0 + w - total, y) } else { (x0 + 4, y + 1) };
                for (k, (_, lab)) in opts.iter().enumerate() {
                    let txt = format!(" {lab} ");
                    let tw = txt.chars().count() as u16;
                    let marcado = elegido && self.editando && k == self.boton;
                    let bst = if marcado { negativo(look).add_modifier(Modifier::BOLD) } else { Style::new().fg(t.fg).bg(t.hl) };
                    put(buf, bx, by, &txt, bst);
                    areas.push(Area { r: Rect::new(bx, by, tw, 1), hit: Hit::Boton(i, k) });
                    bx += tw + 1;
                }
            }
        }
    }
}

/// El valor que se edita va al revés de la selección (oscuro si la selección
/// es clara y al revés), así se nota en todos los looks.
fn negativo(look: &Look) -> Style {
    let t = look.theme;
    let (sel_st, _) = look.sel(true);
    if matches!(sel_st.bg, Some(c) if c == t.fg || c == t.primary) { Style::new().bg(t.base).fg(t.fg) } else { Style::new().bg(t.fg).fg(t.base) }
}

/// Qué es una fila de la tercera columna de la página de apariencia.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ApCosa {
    Uso,
    Combo,
    Guardar,
}

/// Una fila de la página de apariencia: nombre, ¿es la de ahora?, muestra de colores.
type Fila = (String, bool, Vec<(u8, u8, u8)>);
