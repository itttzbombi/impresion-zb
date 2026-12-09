//! La página de prueba de Impresión Z-B, hecha a mano en PDF (sin librerías): 10×15 cm para la etiqueta, 70×40 mm para
//! el código de barras y A4 para la hoja de recogida. La usan el programa y su instalador (instalador/src-tauri/src/main.rs
//! la incluye con #[path]), así las dos pruebas salen siempre iguales. Ej.: pdf_prueba("etiqueta", "ZDesigner ZD421") →
//! la franja negra con el logo, «Si lees esto, imprime bien.», la impresora, la hora, la raya de 5 cm y las esquinas

/// Cómo se llama cada tipo en el historial y en la prueba
pub fn nombre_prueba(tipo: &str) -> &'static str {
    match tipo {
        "etiqueta" => "Etiqueta de prueba",
        "codigos" => "Código de barras de prueba",
        _ => "Hoja de recogida de prueba",
    }
}

/// La hora de aquí (la de Windows), para la página de prueba. Ej.: "09/12/2026 · 13:25"
pub fn hora_local() -> String {
    #[repr(C)]
    struct Hora {
        anyo: u16,
        mes: u16,
        dia_semana: u16,
        dia: u16,
        hora: u16,
        minuto: u16,
        segundo: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(t: *mut Hora);
    }
    let mut h = Hora { anyo: 0, mes: 0, dia_semana: 0, dia: 0, hora: 0, minuto: 0, segundo: 0, ms: 0 };
    unsafe { GetLocalTime(&mut h) };
    format!("{:02}/{:02}/{} · {:02}:{:02}", h.dia, h.mes, h.anyo, h.hora, h.minuto)
}

/// Un número para el PDF, sin ceros de más. Ej.: 12.50 → "12.5"; 198.0 → "198"
pub fn pdf_num(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" { "0".into() } else { s.to_string() }
}
/// Texto para el PDF (latin1, que es lo que entiende la Helvetica de dentro: «ó», «ñ» y «×» sí; lo demás, «?»)
pub fn pdf_latin1(s: &str) -> String {
    s.chars().map(|c| if (c as u32) < 256 { c } else { '?' }).collect::<String>().replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}
/// Un texto en (x, y): Helvetica normal o negrita, en negro o en blanco
pub fn pdf_texto(c: &mut String, x: f32, y: f32, tam: f32, negrita: bool, blanco: bool, t: &str) {
    *c += &format!(
        "BT {} rg /{} {} Tf {} {} Td ({}) Tj ET\n",
        if blanco { "1 1 1" } else { "0 0 0" },
        if negrita { "F2" } else { "F1" },
        pdf_num(tam),
        pdf_num(x),
        pdf_num(y),
        pdf_latin1(t)
    );
}
/// Lo que mide cada letra de la Helvetica (normal y negrita), en milésimas del tamaño, del espacio (32) a la «~» (126):
/// las medidas oficiales de las 14 letras que trae todo PDF. Las letras con tilde miden lo mismo que sin ella
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
    556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const HELVETICA_NEGRITA: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611,
    611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];
/// Cuánto mide un texto en puntos. Ej.: «Si lees esto, imprime bien.» en negrita de 15 → unos 188 puntos
pub fn ancho_helvetica(s: &str, tam: f32, negrita: bool) -> f32 {
    let tabla = if negrita { &HELVETICA_NEGRITA } else { &HELVETICA };
    let base = |c: char| -> char {
        match c {
            'á' | 'à' | 'â' | 'ä' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i', 'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', 'Á' | 'À' => 'A', 'É' | 'È' => 'E', 'Í' | 'Ì' => 'I', 'Ó' | 'Ò' => 'O',
            'Ú' | 'Ù' | 'Ü' => 'U', 'Ñ' => 'N', 'Ç' => 'C', '·' => '.', '×' => '+', otra => otra,
        }
    };
    s.chars()
        .map(|c| {
            let b = base(c) as u32;
            if (32..127).contains(&b) { tabla[(b - 32) as usize] as f32 } else { 556.0 }
        })
        .sum::<f32>()
        * tam
        / 1000.0
}
/// Parte un texto en líneas que quepan en «ancho» puntos (medidas reales de la Helvetica). Una palabra más larga que
/// la línea se parte. Ej.: «NPIB5EE67 (HP LaserJet 200 color M251nw)» en una etiqueta: cabe en una línea
pub fn pdf_lineas(t: &str, tam: f32, negrita: bool, ancho: f32) -> Vec<String> {
    let cabe = |s: &str| ancho_helvetica(s, tam, negrita) <= ancho;
    let mut lineas: Vec<String> = vec![];
    let mut l = String::new();
    for p in t.split_whitespace() {
        let junto = if l.is_empty() { p.to_string() } else { format!("{} {}", l, p) };
        if cabe(&junto) {
            l = junto;
            continue;
        }
        if !l.is_empty() {
            lineas.push(std::mem::take(&mut l));
        }
        l = p.to_string();
        // Una palabra que no cabe ni sola: se parte por donde quepa
        while !cabe(&l) && l.chars().count() > 1 {
            let mut n = l.chars().count() - 1;
            while n > 1 && !cabe(&l.chars().take(n).collect::<String>()) {
                n -= 1;
            }
            lineas.push(l.chars().take(n).collect());
            l = l.chars().skip(n).collect();
        }
    }
    if !l.is_empty() {
        lineas.push(l);
    }
    lineas
}
/// El logo (la impresora con su etiqueta), en blanco sobre la franja negra, de «lado» puntos, con su esquina de arriba
/// a la izquierda en (x, y)
pub fn pdf_logo(c: &mut String, x: f32, y: f32, lado: f32) {
    let s = lado / 64.0;
    let poli = |c: &mut String, pts: &[(f32, f32)], op: &str| {
        for (k, (px, py)) in pts.iter().enumerate() {
            *c += &format!("{} {} {} ", pdf_num(x + px * s), pdf_num(y - py * s), if k == 0 { "m" } else { "l" });
        }
        *c += &format!("h {}\n", op);
    };
    *c += &format!("1 1 1 RG 1 1 1 rg {} w 1 j\n", pdf_num((1.3 * s).max(0.5)));
    poli(c, &[(7.56, 32.52), (28.24, 40.0), (28.24, 56.0), (7.56, 48.52)], "S");
    poli(c, &[(28.24, 40.0), (56.44, 29.8), (56.44, 45.8), (28.24, 56.0)], "S");
    poli(c, &[(7.56, 32.52), (35.76, 22.32), (56.44, 29.8), (28.24, 40.0)], "S");
    poli(c, &[(31.62, 43.28), (45.72, 38.18), (45.72, 40.38), (31.62, 45.48)], "f");
    poli(c, &[(20.81, 34.46), (41.12, 27.11), (41.12, 8.11), (20.81, 15.46)], "f");
    // El código de barras de la etiqueta que sale, en negro sobre el papel blanco
    *c += "0 0 0 RG\n";
    for (bx, y1, y2, g) in [(22.84, 30.72, 22.72, 1.3), (25.08, 29.92, 21.92, 1.7), (27.72, 28.96, 20.96, 0.6), (28.94, 28.52, 20.52, 1.3),
        (31.98, 27.42, 19.42, 1.7), (34.82, 26.39, 18.39, 1.3), (37.67, 25.36, 17.36, 1.7), (39.09, 24.85, 16.85, 0.6)] {
        *c += &format!("{} w {} {} m {} {} l S\n", pdf_num(g * s), pdf_num(x + bx * s), pdf_num(y - y1 * s), pdf_num(x + bx * s), pdf_num(y - y2 * s));
    }
}
/// Una esquina en forma de L en cada rincón: si falta alguna al imprimir, el papel está corrido o cortado
pub fn pdf_esquinas(c: &mut String, w: f32, h: f32, dentro: f32, largo: f32, grosor: f32) {
    *c += &format!("0 0 0 RG {} w 0 J\n", pdf_num(grosor));
    for (x, y, dx, dy) in [(dentro, dentro, 1.0, 1.0), (w - dentro, dentro, -1.0, 1.0), (dentro, h - dentro, 1.0, -1.0), (w - dentro, h - dentro, -1.0, -1.0)] {
        *c += &format!("{} {} m {} {} l {} {} l S\n", pdf_num(x + dx * largo), pdf_num(y), pdf_num(x), pdf_num(y), pdf_num(x), pdf_num(y + dy * largo));
    }
}
/// Una raya de 5 cm con una marca en cada centímetro: si al imprimir no mide 5 cm, la impresora está escalando
pub fn pdf_regla(c: &mut String, x: f32, y: f32, marca: f32, tam_num: f32, grosor: f32) {
    let cm = 72.0 / 2.54;
    *c += &format!("0 0 0 RG {} w {} {} m {} {} l S\n", pdf_num(grosor), pdf_num(x), pdf_num(y), pdf_num(x + 5.0 * cm), pdf_num(y));
    for i in 0..=5 {
        let tx = x + i as f32 * cm;
        *c += &format!("{} {} m {} {} l S\n", pdf_num(tx), pdf_num(y), pdf_num(tx), pdf_num(y + marca));
        pdf_texto(c, tx - tam_num * 0.28, y - tam_num * 1.5, tam_num, false, false, &i.to_string());
    }
}

/// La página de prueba, del tamaño de lo que saca cada impresora (etiqueta 10×15, códigos 70×40 u hoja A4)
pub fn pdf_prueba(tipo: &str, impresora: &str) -> Vec<u8> {
    pdf_prueba_en(tipo, impresora, &hora_local())
}

/// La página de prueba: arriba una franja negra con el logo en blanco y el nombre; debajo, «Si lees esto, imprime bien»,
/// por qué impresora sale, cuándo y de qué papel es; una raya que mide 5 cm y una esquina en cada rincón. Solo blanco y
/// negro (las impresoras de etiquetas no tienen grises). Ej.: la Zebra ZD421, una etiqueta de 10×15 con todo eso
pub fn pdf_prueba_en(tipo: &str, impresora: &str, cuando: &str) -> Vec<u8> {
    let (w, h): (f32, f32) = match tipo {
        "etiqueta" => (283.0, 425.0),
        "codigos" => (198.0, 113.0),
        _ => (595.0, 842.0),
    };
    let titulo = nombre_prueba(tipo);
    let mut c = String::new();
    if tipo == "codigos" {
        // 70×40 mm: todo en pequeño y en pocas líneas
        let m = 6.0;
        c += &format!("0 0 0 rg {} {} {} {} re f\n", pdf_num(m), pdf_num(h - m - 30.0), pdf_num(w - 2.0 * m), pdf_num(30.0));
        pdf_logo(&mut c, m + 4.0, h - m - 4.0, 22.0);
        pdf_texto(&mut c, m + 31.0, h - m - 14.5, 11.0, true, true, "Impresión Z-B");
        pdf_texto(&mut c, m + 31.0, h - m - 24.0, 6.5, false, true, titulo);
        let x = m + 4.0;
        pdf_texto(&mut c, x, 64.0, 8.0, true, false, "Si lees esto, imprime bien.");
        let imp = pdf_lineas(&format!("Impresora: {}", impresora), 6.5, false, w - 2.0 * m - 8.0);
        let mut l1 = imp.first().cloned().unwrap_or_default();
        if imp.len() > 1 {
            l1 = l1.chars().take(l1.chars().count().saturating_sub(3)).collect::<String>() + "...";
        }
        pdf_texto(&mut c, x, 54.0, 6.5, false, false, &l1);
        pdf_texto(&mut c, x, 46.0, 6.5, false, false, cuando);
        pdf_regla(&mut c, x, 31.0, 4.0, 5.0, 1.0);
        pdf_texto(&mut c, x, 11.0, 5.5, false, false, "Si ves las 4 esquinas, sale centrada.");
        pdf_esquinas(&mut c, w, h, 2.5, 8.0, 1.0);
    } else {
        // Etiqueta 10×15 (k = 1) u hoja A4 (todo un 60 % más grande)
        let k = if tipo == "hoja" { 1.6 } else { 1.0 };
        let m = 14.0 * k;
        let banda = 84.0 * k;
        c += &format!("0 0 0 rg {} {} {} {} re f\n", pdf_num(m), pdf_num(h - m - banda), pdf_num(w - 2.0 * m), pdf_num(banda));
        pdf_logo(&mut c, m + 12.0 * k, h - m - 12.0 * k, 60.0 * k);
        pdf_texto(&mut c, m + 84.0 * k, h - m - 38.0 * k, 21.0 * k, true, true, "Impresión Z-B");
        pdf_texto(&mut c, m + 84.0 * k, h - m - 56.0 * k, 10.5 * k, false, true, titulo);
        let x = m + 6.0 * k;
        let ancho = w - 2.0 * m - 12.0 * k;
        let mut y = h - m - banda - 34.0 * k;
        pdf_texto(&mut c, x, y, 15.0 * k, true, false, "Si lees esto, imprime bien.");
        y -= 34.0 * k;
        let papel = match tipo {
            "hoja" => "A4 (21 × 29,7 cm)",
            _ => "10 × 15 cm",
        };
        for (etq, valor) in [("IMPRESORA", impresora), ("CUÁNDO", cuando), ("PAPEL", papel)] {
            pdf_texto(&mut c, x, y, 7.5 * k, true, false, etq);
            y -= 14.0 * k;
            for l in pdf_lineas(valor, 11.0 * k, false, ancho) {
                pdf_texto(&mut c, x, y, 11.0 * k, false, false, &l);
                y -= 14.0 * k;
            }
            y -= 10.0 * k;
        }
        pdf_texto(&mut c, x, y, 7.5 * k, true, false, "ESTA RAYA MIDE 5 CM");
        pdf_regla(&mut c, x, y - 16.0 * k, 6.0 * k, 7.0 * k, 1.6 * k);
        let nota = if tipo == "hoja" { "Si ves las cuatro esquinas, la hoja sale centrada." } else { "Si ves las cuatro esquinas, la etiqueta sale centrada." };
        let lineas = pdf_lineas(nota, 8.5 * k, false, ancho);
        for (n, l) in lineas.iter().enumerate() {
            pdf_texto(&mut c, x, m + 12.0 * k + (lineas.len() - 1 - n) as f32 * 11.0 * k, 8.5 * k, false, false, l);
        }
        pdf_esquinas(&mut c, w, h, 5.0, 16.0 * k, 1.4);
    }
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>",
            pdf_num(w),
            pdf_num(h)
        ),
        // La longitud en bytes del PDF, que es latin1: «ó» es 1 byte, no los 2 de UTF-8
        format!("<< /Length {} >>\nstream\n{}endstream", c.chars().count(), c),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut pos = vec![];
    for (i, o) in objs.iter().enumerate() {
        pos.push(out.len());
        let bytes: Vec<u8> = format!("{} 0 obj\n{}\nendobj\n", i + 1, o).chars().map(|c| c as u32 as u8).collect();
        out.extend(bytes);
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for p in pos {
        x += &format!("{:010} 00000 n \n", p);
    }
    x += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, xref);
    out.extend(x.into_bytes());
    out
}
