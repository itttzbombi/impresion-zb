// Instalar Impresión Z-B: el instalador propio, con la ventana del boceto aprobado (Gestion\bocetos-impresion-zb.html,
// pestaña «Instalador»): Bienvenida, Impresora, Ajustes, Instalación y Listo.
//
// Lo de instalar lo hace el instalador estándar que Tauri genera para el programa (NSIS en modo «currentUser»): va dentro
// de este ejecutable, se saca a la carpeta temporal y se lanza en silencio (/S). Después se guardan en config.json la
// impresora y los ajustes elegidos.
// Ej.: Pompi elige la «ZDesigner ZD421», deja «Arrancar con Windows» y pulsa Instalar → el instalador estándar copia el
// programa en %LOCALAPPDATA%\Impresión Z-B; este guarda la Zebra en %APPDATA%\Impresión Z-B\config.json y, al pulsar
// Terminar, abre Impresión Z-B, que ya imprime por ella.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// El instalador estándar del programa (src-tauri\target\release\bundle\nsis\*-setup.exe): lo copia aquí construir.bat
const SETUP: &[u8] = include_bytes!("../incrustado/impresion-zb-setup.exe");
/// Para «Imprimir prueba» antes de instalar: el mismo SumatraPDF que lleva el programa
const SUMATRA: &[u8] = include_bytes!("../../../src-tauri/recursos/SumatraPDF.exe");
/// Lo que dice el tauri.conf.json del programa (lo lee build.rs). El instalador estándar lo usa para la carpeta, el
/// registro y los atajos. Ej.: «Impresión Z-B», versión «1.0.0», de «Z-Bombilla»
const PRODUCTO: &str = env!("IZB_PRODUCTO");
const EDITOR: &str = env!("IZB_EDITOR");
const VERSION: &str = env!("IZB_VERSION");
/// La carpeta de los ajustes en %APPDATA%: la misma que carpeta() del programa (src-tauri/src/main.rs)
const CARPETA_AJUSTES: &str = "Impresión Z-B";
/// Que PowerShell y SumatraPDF no abran ninguna ventana negra
const SIN_VENTANA: u32 = 0x0800_0000;
/// Mientras instala, la ventana no se cierra (ni con su X ni con Alt+F4): el instalador estándar quedaría a medias
static INSTALANDO: AtomicBool = AtomicBool::new(false);

/// Los ajustes que se escriben la primera vez: el formato de Config del programa, con la impresora vacía hasta elegirla
const FABRICA: &str = r#"{"impresoras":[{"nombre":"","windows":"","docs":[],"opciones":{"copias":1,"ajuste":"fit","orientacion":"","color":"monochrome","caras":"simplex"}}],"varias":false,"auto_crear":true,"auto_reimprimir":true,"vistos":["etiqueta"],"modo":"simple","tema":"claro","virtuales":false,"arranque":true,"minimizado":true,"avisos":true,"sonido":false,"actualizar_solo":true,"canal":"estable","historial_dias":30}"#;

/// La carpeta temporal de esta vez (el instalador estándar, SumatraPDF y el PDF de prueba): se borra al cerrar.
/// Ej.: C:\Users\almacen\AppData\Local\Temp\izb-instalador-4242
fn temporal() -> PathBuf {
    std::env::temp_dir().join(format!("izb-instalador-{}", std::process::id()))
}

/// Deja un fichero de los que van dentro en la carpeta temporal (si ya está entero, no lo vuelve a escribir) y da su ruta.
/// Ej.: sacar("SumatraPDF.exe", SUMATRA) → …\Temp\izb-instalador-4242\SumatraPDF.exe
fn sacar(nombre: &str, datos: &[u8]) -> Result<PathBuf, String> {
    let f = temporal().join(nombre);
    if std::fs::metadata(&f).map(|m| m.len() != datos.len() as u64).unwrap_or(true) {
        std::fs::create_dir_all(temporal())
            .and_then(|_| std::fs::write(&f, datos))
            .map_err(|e| format!("No se ha podido preparar {}: {}", nombre, e))?;
    }
    Ok(f)
}

fn powershell(cmd: &str) -> Result<String, String> {
    let completo = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; {}", cmd);
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &completo])
        .creation_flags(SIN_VENTANA)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Un valor de texto del registro del usuario (HKCU), o None si no está. El valor «(Predeterminado)» es «(default)».
/// Si viene entre comillas (así deja el instalador estándar DisplayIcon), lo de dentro.
/// Ej.: leer_registro(r"Software\Z-Bombilla\Impresión Z-B", "(default)") → C:\Users\almacen\AppData\Local\Impresión Z-B
fn leer_registro(clave: &str, valor: &str) -> Option<String> {
    let q = |s: &str| s.replace('\'', "''");
    let s = powershell(&format!("(Get-ItemProperty -LiteralPath 'HKCU:\\{}' -ErrorAction SilentlyContinue).'{}'", q(clave), q(valor))).ok()?;
    let s = s.trim();
    let s = s.strip_prefix('"').and_then(|r| r.split('"').next()).unwrap_or(s);
    (!s.is_empty()).then(|| s.to_string())
}

// ── Las impresoras ──

/// Una impresora de Windows de verdad: las de PDF, XPS, OneNote y fax no salen (no imprimen en papel)
#[derive(Serialize, Debug, PartialEq)]
struct Impresora {
    nombre: String,
    predeterminada: bool,
    /// Windows la tiene sin conexión (apagada, sin cable o «usar sin conexión»)
    desconectada: bool,
    /// Parece de etiquetas por su nombre: sale la primera y con «Parece de etiquetas»
    etiquetas: bool,
    /// Por su puerto: «USB», «Red» o "" si no se sabe
    conexion: &'static str,
}

/// Lo que da Windows (nombre|predeterminada|sin conexión|estado|puerto por línea, como lo pregunta el programa) → las
/// impresoras de verdad: primero las de etiquetas, luego la predeterminada y luego las demás. El estado 7 es «sin conexión».
/// Ej.: «ZDesigner ZD421-203dpi ZPL|True|False|3|USB001» → la Zebra, de etiquetas, predeterminada, por USB
fn leer_impresoras(s: &str) -> Vec<Impresora> {
    let mut l: Vec<Impresora> = s
        .lines()
        .filter_map(|l| {
            let mut p = l.trim().rsplitn(5, '|');
            let puerto = p.next()?.trim().to_uppercase();
            let estado = p.next()?.trim().to_string();
            let fuera = p.next()?.trim() == "True";
            let def = p.next()?.trim() == "True";
            let nombre = p.next()?.trim().to_string();
            let n = nombre.to_uppercase();
            let de_mentira = ["PORTPROMPT:", "XPSPORT:", "NUL:", "SHRFAX:", "FILE:"].contains(&puerto.as_str())
                || ["PDF", "XPS", "ONENOTE", "FAX"].iter().any(|x| n.contains(x));
            if nombre.is_empty() || de_mentira {
                return None;
            }
            let etiquetas = ["ZEBRA", "ZDESIGNER", "BROTHER QL", "DYMO", "TSC", "GODEX", "LABEL", "ETIQ"].iter().any(|x| n.contains(x));
            // Ej.: USB001 → USB; IP_10.0.0.9, WSD-…, 192.168.1.50 o \\servidor\zebra → Red
            let conexion = if puerto.starts_with("USB") {
                "USB"
            } else if ["IP_", "WSD", "\\\\", "HTTP"].iter().any(|x| puerto.starts_with(x)) || puerto.starts_with(|c: char| c.is_ascii_digit()) {
                "Red"
            } else {
                ""
            };
            Some(Impresora { nombre, predeterminada: def, desconectada: fuera || estado == "7", etiquetas, conexion })
        })
        .collect();
    l.sort_by_key(|i| (!i.etiquetas, !i.predeterminada));
    l
}

// Lo que tarda (PowerShell, imprimir, instalar) va aparte, en segundo plano: si no, la ventana se queda congelada
/// Las impresoras de Windows, preguntadas ahora (tarda 1-3 s)
#[tauri::command]
async fn impresoras() -> Result<Vec<Impresora>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        powershell("Get-CimInstance Win32_Printer -Property Name,Default,WorkOffline,PrinterStatus,PortName | ForEach-Object { $_.Name + '|' + $_.Default + '|' + $_.WorkOffline + '|' + $_.PrinterStatus + '|' + $_.PortName }")
            .map(|s| leer_impresoras(&s))
            .map_err(|e| format!("No se ha podido preguntar a Windows por las impresoras: {}", e))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// La página de prueba: la misma del programa (src-tauri/src/prueba.rs), para que salgan iguales. Ej.: «Imprimir prueba»
/// con la Zebra → la etiqueta de 10×15 con el logo, la impresora, la hora, la raya de 5 cm y las esquinas
#[path = "../../../src-tauri/src/prueba.rs"]
mod prueba;

/// Espera a que acabe el programa, como mucho «max»; si no, lo cierra y da el error. true = acabó bien (del programa)
fn esperar(mut hijo: std::process::Child, max: Duration) -> Result<bool, String> {
    let fin = std::time::Instant::now() + max;
    loop {
        match hijo.try_wait() {
            Ok(Some(st)) => return Ok(st.success()),
            Ok(None) if std::time::Instant::now() >= fin => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err(format!("La impresora no responde en {} s: ¿está encendida, con papel y conectada?", max.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Saca la página de prueba de 10×15 por la impresora elegida, con SumatraPDF y las opciones de fábrica del programa
/// (ajustar a la página, 1 copia, blanco y negro, una cara). Ej.: «ZDesigner ZD421-203dpi ZPL» → sale la etiqueta de prueba
#[tauri::command]
async fn imprimir_prueba(impresora: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if impresora.is_empty() {
            return Err("Elige antes una impresora".to_string());
        }
        let sumatra = sacar("SumatraPDF.exe", SUMATRA)?;
        let pdf = temporal().join("prueba.pdf");
        std::fs::write(&pdf, prueba::pdf_prueba("etiqueta", &impresora)).map_err(|e| format!("No se ha podido preparar la página de prueba: {}", e))?;
        let hijo = Command::new(&sumatra)
            .args(["-print-to", &impresora, "-silent", "-print-settings", "fit,1x,monochrome,simplex"])
            .arg(&pdf)
            .creation_flags(SIN_VENTANA)
            .spawn()
            .map_err(|e| format!("No se ha podido abrir SumatraPDF: {}", e))?;
        let r = esperar(hijo, Duration::from_secs(60));
        let _ = std::fs::remove_file(&pdf);
        if r? { Ok(()) } else { Err("SumatraPDF no ha podido imprimir".to_string()) }
    })
    .await
    .map_err(|e| e.to_string())?
}

// ── Instalar ──

/// Dónde instala el instalador estándar (lo mismo que hace al arrancar): en la carpeta de la vez anterior, si la apuntó
/// (HKCU\Software\Z-Bombilla\Impresión Z-B), o en %LOCALAPPDATA%\Impresión Z-B. No se elige: en modo «currentUser» va
/// siempre en la carpeta del usuario, sin pedir permisos de administrador. Ej.: C:\Users\almacen\AppData\Local\Impresión Z-B
#[tauri::command]
async fn carpeta() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        leer_registro(&format!(r"Software\{}\{}", EDITOR, PRODUCTO), "(default)")
            .unwrap_or_else(|| format!(r"{}\{}", std::env::var("LOCALAPPDATA").unwrap_or_default(), PRODUCTO))
    })
    .await
    .map_err(|e| e.to_string())
}

/// config.json con lo elegido. Si ya había uno (se reinstala), se conserva todo y solo cambian la impresora de Windows de
/// la primera, «arranque» y «actualizar_solo»; sin impresora elegida (no había ninguna), se queda la que tuviera.
/// Ej.: con dos impresoras y el tema oscuro, siguen las dos y el tema oscuro, y la primera pasa a ser la Zebra elegida
fn ajustar_config(antes: Option<&str>, impresora: &str, arranque: bool, actualizar: bool) -> serde_json::Value {
    let fabrica: serde_json::Value = serde_json::from_str(FABRICA).expect("FABRICA es JSON");
    let mut c = antes.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).filter(|v| v.is_object()).unwrap_or_else(|| fabrica.clone());
    // Sin impresoras (o con la primera rota), las de fábrica
    if !c["impresoras"].get(0).is_some_and(|i| i.is_object()) {
        c["impresoras"] = fabrica["impresoras"].clone();
    }
    if !impresora.is_empty() {
        c["impresoras"][0]["windows"] = impresora.into();
    }
    c["arranque"] = arranque.into();
    c["actualizar_solo"] = actualizar.into();
    c
}

fn guardar_ajustes(impresora: &str, arranque: bool, actualizar: bool) -> Result<(), String> {
    let dir = PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join(CARPETA_AJUSTES);
    let f = dir.join("config.json");
    let c = ajustar_config(std::fs::read_to_string(&f).ok().as_deref(), impresora, arranque, actualizar);
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&f, serde_json::to_string_pretty(&c).unwrap_or_default()))
        .map_err(|e| format!("No se han podido guardar los ajustes en {}: {}", f.display(), e))
}

/// Instala: la ventana oye «fase» y pone el texto de cada una en la barra de progreso.
/// 0 «Copiando archivos», 1 «Preparando el motor de impresión», 2 «Guardando tus ajustes», 3 «Creando los accesos»
#[tauri::command]
async fn instalar(app: AppHandle, impresora: String, arranque: bool, actualizar: bool, escritorio: bool) -> Result<(), String> {
    if INSTALANDO.swap(true, Ordering::SeqCst) {
        return Err("Ya se está instalando".to_string());
    }
    let r = tauri::async_runtime::spawn_blocking(move || instalar_ya(&app, &impresora, arranque, actualizar, escritorio))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    INSTALANDO.store(false, Ordering::SeqCst);
    r
}

fn instalar_ya(app: &AppHandle, impresora: &str, arranque: bool, actualizar: bool, escritorio: bool) -> Result<(), String> {
    let _ = app.emit("fase", 0);
    let setup = sacar("impresion-zb-setup.exe", SETUP)?;
    let _ = app.emit("fase", 1);
    // /S: en silencio, sin ninguna ventana. Instala en la carpeta de carpeta(), crea los atajos del menú Inicio y del
    // escritorio y, si Impresión Z-B estaba abierto, lo cierra él solo antes de cambiarlo. Acaba con 0 si todo fue bien
    let estado = Command::new(&setup).arg("/S").status();
    let _ = std::fs::remove_file(&setup);
    match estado {
        Ok(s) if s.success() => {}
        Ok(s) => {
            return Err(format!(
                "El instalador de {p} se ha parado (código {}). Vuelve a intentarlo; si se repite, cierra antes {p} si está abierto (clic derecho en su icono junto al reloj › Salir).",
                s.code().unwrap_or(-1),
                p = PRODUCTO
            ))
        }
        Err(e) => return Err(format!("No se ha podido lanzar el instalador de {}: {}", PRODUCTO, e)),
    }
    let _ = app.emit("fase", 2);
    guardar_ajustes(impresora, arranque, actualizar)?;
    let _ = app.emit("fase", 3);
    // El atajo del escritorio lo crea siempre el instalador estándar en silencio: sin la casilla, se quita.
    // Ej.: C:\Users\almacen\Desktop\Impresión Z-B.lnk (o el escritorio de OneDrive, si Windows lo tiene allí)
    if !escritorio {
        if let Ok(d) = app.path().desktop_dir() {
            let _ = std::fs::remove_file(d.join(format!("{}.lnk", PRODUCTO)));
        }
    }
    Ok(())
}

/// Abre el programa instalado. Su ruta, la que apuntó el instalador estándar en el registro (DisplayIcon de su entrada en
/// «Aplicaciones instaladas»). Ej.: C:\Users\almacen\AppData\Local\Impresión Z-B\impresion-zb.exe
#[tauri::command]
async fn abrir_programa() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let exe = leer_registro(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", PRODUCTO), "DisplayIcon")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("No encuentro {} instalado: ábrelo desde el menú Inicio", PRODUCTO))?;
        let mut c = Command::new(&exe);
        if let Some(d) = exe.parent() {
            c.current_dir(d);
        }
        c.spawn().map(|_| ()).map_err(|e| format!("No se ha podido abrir {}: {}", PRODUCTO, e))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![impresoras, imprimir_prueba, carpeta, instalar, abrir_programa])
        .setup(|app| {
            // La versión del programa y lo que pesa este instalador, para el pie de la izquierda, ya en la página al abrirla
            let mb = std::env::current_exe().and_then(std::fs::metadata).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
            let datos = serde_json::json!({"version": VERSION, "mb": (mb * 10.0).round() / 10.0});
            // La ventana se hace aquí y no en tauri.conf.json para dejar los datos del navegador (WebView2) en la carpeta
            // temporal: si no, quedarían para siempre en %LOCALAPPDATA%\com.zbombilla.impresionzb.instalador
            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("index.html".into()))
                .title(format!("Instalar {}", PRODUCTO))
                .inner_size(900.0, 580.0)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .shadow(true)
                .center()
                .data_directory(std::env::temp_dir().join("izb-instalador-webview"))
                .initialization_script(format!("window.IZB = {};", datos))
                .build()?;
            Ok(())
        })
        .on_window_event(|w, ev| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                if INSTALANDO.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = w.emit("no-cerrar", ());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("El instalador de Impresión Z-B no ha podido arrancar")
        .run(|_, ev| {
            if let tauri::RunEvent::Exit = ev {
                let _ = std::fs::remove_dir_all(temporal());
            }
        });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_las_impresoras_de_verdad() {
        // Lo que da Windows en el PC de Alexis (09/12), desordenado a propósito, más una Brother de red apagada
        let l = leer_impresoras("NPIB5EE67 (HP LaserJet 200 color M251nw)|False|False|3|WSD-aa76a18e-9001\r\nOneNote (Desktop)|False|False|3|nul:\r\nZDesigner ZD421-203dpi ZPL|True|False|3|USB001\r\nMicrosoft Print to PDF|False|False|3|PORTPROMPT:\r\n\r\nraro sin barras\r\nBrother QL-820NWB|False|True|7|IP_10.0.0.9");
        // Fuera las de mentira; primero las de etiquetas (la predeterminada delante) y luego las demás
        let nombres: Vec<&str> = l.iter().map(|i| i.nombre.as_str()).collect();
        assert_eq!(nombres, ["ZDesigner ZD421-203dpi ZPL", "Brother QL-820NWB", "NPIB5EE67 (HP LaserJet 200 color M251nw)"]);
        assert!(l[0].etiquetas && l[0].predeterminada && !l[0].desconectada && l[0].conexion == "USB");
        assert!(l[1].etiquetas && l[1].desconectada && l[1].conexion == "Red");
        assert!(!l[2].etiquetas && !l[2].predeterminada && l[2].conexion == "Red");
    }

    #[test]
    fn la_primera_vez_escribe_los_ajustes_de_fabrica() {
        let mut esperado: serde_json::Value = serde_json::from_str(FABRICA).unwrap();
        esperado["impresoras"][0]["windows"] = "ZDesigner ZD421".into();
        esperado["actualizar_solo"] = false.into();
        assert_eq!(ajustar_config(None, "ZDesigner ZD421", true, false), esperado);
        // Un fichero roto, como si no hubiera
        assert_eq!(ajustar_config(Some("{roto"), "ZDesigner ZD421", true, false), esperado);
    }

    #[test]
    fn al_reinstalar_conserva_lo_demas() {
        let antes = r#"{"impresoras":[{"nombre":"Zebra del almacén","windows":"Zebra vieja","docs":["etiqueta"]},{"nombre":"HP","windows":"HP LaserJet","docs":["hoja"]}],"varias":true,"tema":"oscuro","arranque":false,"actualizar_solo":false}"#;
        let c = ajustar_config(Some(antes), "ZDesigner ZD421", true, true);
        assert_eq!(c["impresoras"][0]["windows"], "ZDesigner ZD421");
        assert_eq!(c["impresoras"][0]["nombre"], "Zebra del almacén");
        assert_eq!(c["impresoras"][1]["windows"], "HP LaserJet");
        assert_eq!(c["tema"], "oscuro");
        assert_eq!(c["varias"], true);
        assert_eq!(c["arranque"], true);
        assert_eq!(c["actualizar_solo"], true);
        // Sin impresora elegida (no había ninguna), se queda la de antes
        assert_eq!(ajustar_config(Some(antes), "", true, true)["impresoras"][0]["windows"], "Zebra vieja");
        // Un fichero sin impresoras: la de fábrica, con la elegida
        let sin = ajustar_config(Some(r#"{"impresoras":[]}"#), "Zebra", false, true);
        assert_eq!(sin["impresoras"][0]["windows"], "Zebra");
        assert_eq!(sin["impresoras"][0]["opciones"]["ajuste"], "fit");
    }

    #[test]
    fn el_pdf_de_prueba_es_un_pdf_bien_formado() {
        let pdf = prueba::pdf_prueba("etiqueta", "NPIB5EE67 (HP LaserJet 200 color M251nw)");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // Byte a byte (el PDF es latin1): la tabla xref apunta justo al principio de cada objeto
        let busca = |de: usize, que: &[u8]| pdf[de..].windows(que.len()).position(|w| w == que).map(|p| p + de).unwrap();
        let xref = busca(0, b"xref\n");
        let sx = busca(0, b"startxref\n") + 10;
        let inicio: usize = String::from_utf8_lossy(&pdf[sx..]).lines().next().unwrap().parse().unwrap();
        assert_eq!(inicio, xref);
        let tabla = String::from_utf8_lossy(&pdf[xref..]).to_string();
        for (i, l) in tabla.lines().skip(3).take(6).enumerate() {
            let pos: usize = l[..10].parse().unwrap();
            assert!(pdf[pos..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {} mal apuntado", i + 1);
        }
        // El contenido mide lo que dice su /Length
        let ini = busca(0, b"stream\n") + 7;
        let fin = busca(ini, b"endstream");
        let ln = busca(0, b"/Length ") + 8;
        let largo: usize = String::from_utf8_lossy(&pdf[ln..]).split_whitespace().next().unwrap().parse().unwrap();
        assert_eq!(largo, fin - ini);
        // 10×15, la frase de la prueba y el nombre de la impresora entero (si no cabe, baja de línea; nunca se corta)
        let txt: String = pdf.iter().map(|&b| b as char).collect();
        assert!(txt.contains("/MediaBox [0 0 283 425]"));
        assert!(txt.contains("Si lees esto, imprime bien."));
        assert!(txt.contains("NPIB5EE67"));
    }
}
