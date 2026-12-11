// Impresión Z-B: imprime en el PC del almacén lo que le manda la página «Pedidos» de Shipping (etiquetas y hojas de recogida),
// cada cosa en su impresora y sin el diálogo de Chrome.
//
// La página le habla por un servidor que solo existe en este PC (127.0.0.1:17710):
//   GET  /estado       ¿está el programa? y qué impresora tiene cada tipo
//   GET  /impresoras   las impresoras de Windows
//   POST /imprimir     {"tipo": "etiqueta" | "codigos" | "hoja", "nombre": "403-9253026", "pdf": "<PDF en base64>"}
// Ej.: Pompi escanea lo último del pedido 403-9253026; la página manda el PDF de la etiqueta a /imprimir con
// tipo «etiqueta», y el programa lo saca por la Zebra elegida en su ventana.
// Sin ventana negra de consola, tampoco en la versión de pruebas (debug)
#![windows_subsystem = "windows"]

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

mod prueba;
use prueba::pdf_prueba;

const PUERTO: u16 = 17710;
/// Webs que pueden mandar a imprimir: Shipping, la copia local para pruebas y el boceto abierto como fichero («null»).
/// Además, cualquier `http://<algo>.z-bombilla.local:8080` (ver `origen_permitido`)
const ORIGENES: [&str; 4] = ["https://shipping.z-bombilla.com", "http://localhost:8080", "http://localhost", "null"];

/// ¿Puede esta web mandar a imprimir? Las de ORIGENES y el servidor desplegado en local desde NetBeans, con cualquier
/// subdominio (shipping, prestashop, tiendas…). Ej.: «http://prestashop.z-bombilla.local:8080» sí;
/// «http://z-bombilla.local.evil.com:8080» no (no termina en .z-bombilla.local:8080)
fn origen_permitido(o: &str) -> bool {
    if ORIGENES.contains(&o) {
        return true;
    }
    match o.strip_prefix("http://").and_then(|r| r.strip_suffix(".z-bombilla.local:8080")) {
        // Solo letras, números, «-» y «.»: nada de «@», «/» ni «:» que cambien a dónde apunta de verdad
        Some(sub) => !sub.is_empty() && sub.split('.').all(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
        None => false,
    }
}
/// Que PowerShell y SumatraPDF no abran ninguna ventana negra
const SIN_VENTANA: u32 = 0x0800_0000;

/// Lo que en Chrome se elige en el diálogo de imprimir, puesto una vez para cada impresora (vale para todo lo que sale
/// por ella: lleva un solo tipo de papel). Ej.: la Zebra pequeña, a tamaño real; la HP, todo de fábrica.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
struct Opciones {
    copias: u32,
    ajuste: String,      // noscale (tamaño real) | fit (ajustar a la página) | shrink (reducir si no cabe)
    orientacion: String, // "" (automática) | portrait | landscape
    color: String,       // color | monochrome
    caras: String,       // simplex | duplex | duplexshort
}
impl Default for Opciones {
    fn default() -> Self {
        Opciones { copias: 1, ajuste: "fit".into(), orientacion: String::new(), color: "monochrome".into(), caras: "simplex".into() }
    }
}
impl Opciones {
    /// Para SumatraPDF: -print-settings "fit,2x,monochrome,duplex,landscape"
    fn ajustes(&self) -> String {
        let limpia = |s: &str, val: &[&str], def: &str| if val.contains(&s) { s.to_string() } else { def.to_string() };
        let mut v = vec![
            limpia(&self.ajuste, &["noscale", "fit", "shrink"], "fit"),
            format!("{}x", self.copias.clamp(1, 20)),
            limpia(&self.color, &["color", "monochrome"], "monochrome"),
            limpia(&self.caras, &["simplex", "duplex", "duplexshort"], "simplex"),
        ];
        if self.orientacion == "portrait" || self.orientacion == "landscape" {
            v.push(self.orientacion.clone());
        }
        v.join(",")
    }
}

/// Una impresora del programa. Ej.: «Zebra del almacén», que en Windows es la «ZDesigner ZD421-203dpi» y saca las
/// etiquetas de envío
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
struct Impresora {
    /// El nombre que le pone la empresa (con «Varias impresoras»). Vacío: se enseña el de Windows
    nombre: String,
    /// Cómo se llama en Windows
    windows: String,
    /// Qué sale por ella con «Varias impresoras»: «etiqueta», «codigos», «hoja». Cada tipo, por una sola
    docs: Vec<String>,
    opciones: Opciones,
}

/// Los ajustes, en %APPDATA%\Impresión Z-B\config.json. Lo que falte en el fichero toma lo de fábrica
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Config {
    /// De fábrica, una (la que se elige en el instalador o en Impresoras)
    impresoras: Vec<Impresora>,
    /// La casilla «Varias impresoras» de Ajustes: sin ella, todo sale por la primera
    varias: bool,
    /// Los documentos que ya han llegado alguna vez. De fábrica, solo etiquetas: hojas y códigos aparecen al llegar el
    /// primero (la mayoría de empresas solo imprime etiquetas y no tiene por qué ver lo demás)
    vistos: Vec<String>,
    /// «simple» o «avanzado»
    modo: String,
    /// «claro», «oscuro» o «windows»
    tema: String,
    /// Enseñar también las impresoras de PDF y parecidas (Avanzado), para probar sin gastar etiquetas
    virtuales: bool,
    arranque: bool,
    /// Al arrancar con Windows, sin abrir la ventana: solo el icono junto al reloj. Abierto a mano, sale la ventana
    minimizado: bool,
    /// Un aviso de Windows si algo falla (sin papel, apagada…)
    avisos: bool,
    sonido: bool,
    actualizar_solo: bool,
    /// «estable» o «pruebas»
    canal: String,
    /// Días que se guarda cada trabajo con su PDF (para la vista previa y reimprimir)
    historial_dias: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            impresoras: vec![Impresora::default()],
            varias: false,
            vistos: vec!["etiqueta".into()],
            modo: "simple".into(),
            tema: "claro".into(),
            virtuales: false,
            arranque: false,
            minimizado: true,
            avisos: true,
            sonido: false,
            actualizar_solo: true,
            canal: "estable".into(),
            historial_dias: 30,
        }
    }
}

/// Los tres tipos que se imprimen
const TIPOS: [&str; 3] = ["etiqueta", "codigos", "hoja"];

/// Por qué impresora sale cada tipo: con una, por la primera; con varias, por la que lo tenga (si ninguna, la primera).
/// Ej.: con «Varias impresoras» y las hojas en la HP, la hoja de recogida sale por la HP y la etiqueta por la Zebra
fn impresora_para<'a>(c: &'a Config, tipo: &str) -> Option<&'a Impresora> {
    if c.varias {
        if let Some(i) = c.impresoras.iter().find(|i| i.docs.iter().any(|d| d == tipo)) {
            return Some(i);
        }
    }
    c.impresoras.first()
}

/// La impresora de Windows y las opciones (para SumatraPDF) de cada tipo. Un tipo desconocido, ninguna
fn impresora_de(c: &Config, tipo: &str) -> (String, String) {
    if !TIPOS.contains(&tipo) {
        return (String::new(), String::new());
    }
    impresora_para(c, tipo).map(|i| (i.windows.clone(), i.opciones.ajustes())).unwrap_or_default()
}

/// Cómo se le llama a una impresora en pantalla: con varias, su nombre; si no, el de Windows
fn nombre_de(c: &Config, i: &Impresora) -> String {
    if c.varias && !i.nombre.trim().is_empty() { i.nombre.trim().to_string() } else { i.windows.clone() }
}

/// La primera vez que llega un tipo (p. ej. la primera hoja de recogida) se apunta como visto y, con varias impresoras,
/// sale por la primera hasta que se elija otra. Devuelve si ha cambiado algo (entonces se guarda y se avisa a la ventana)
fn registrar_tipo(c: &mut Config, tipo: &str) -> bool {
    if !TIPOS.contains(&tipo) || c.vistos.iter().any(|v| v == tipo) {
        return false;
    }
    c.vistos.push(tipo.to_string());
    if c.varias && !c.impresoras.iter().any(|i| i.docs.iter().any(|d| d == tipo)) {
        if let Some(i) = c.impresoras.first_mut() {
            i.docs.push(tipo.to_string());
        }
    }
    true
}

/// Lo que ve Shipping en /estado: por qué impresora sale cada cosa y si imprime sola al crear y al reimprimir
fn estado_json(c: &Config) -> serde_json::Value {
    let nombre = |tipo: &str| impresora_para(c, tipo).map(|i| nombre_de(c, i)).unwrap_or_default();
    serde_json::json!({
        "ok": true,
        "programa": "Impresión Z-B",
        "version": env!("CARGO_PKG_VERSION"),
        "etiqueta": nombre("etiqueta"),
        "codigos": nombre("codigos"),
        "hoja": nombre("hoja"),
    })
}

/// Un trabajo del historial. Se guarda en historial.json y su PDF en historial\<ms>.pdf, para la vista previa y para
/// reimprimir. Ej.: {ms: 1796813060004, tipo: "etiqueta", nombre: "Pedido 403-9253026-1185023", origen: "Nuevo envío",
/// impresora: "Zebra del almacén", ok: true}
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
struct Trabajo {
    /// Cuándo (milisegundos desde 1970): la ventana lo pone en hora de aquí. También es su número (no se repite)
    ms: u64,
    tipo: String,
    nombre: String,
    /// De dónde vino, si lo dice Shipping: «Nuevo envío», «Reimprimir», «Escanear», «Hoja de recogida»… o «Prueba»
    origen: String,
    impresora: String,
    ok: bool,
    detalle: String,
    /// Si su PDF está guardado (se puede ver y reimprimir)
    pdf: bool,
}

struct Estado {
    config: Mutex<Config>,
    historial: Mutex<Vec<Trabajo>>,
    /// El número del último trabajo: el siguiente, siempre mayor (dos en el mismo milisegundo no se pisan)
    ultimo: Mutex<u64>,
    /// Las impresoras de Windows, buscadas al arrancar y recordadas (preguntar cuesta 1-3 s)
    impresoras: Mutex<Option<Vec<ImpresoraWindows>>>,
    /// De una en una a la impresora: así salen en el orden en que llegan, aunque lleguen a la vez
    cola: Mutex<()>,
    /// La versión nueva que hay para instalar, si la hay. Ej.: Some("1.1.0")
    nueva: Mutex<Option<String>>,
}

/// Un cerrojo que no se rompe: si algo falló con él cogido, se sigue con lo que hay (antes, el programa se quedaba bloqueado)
fn coger<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn ahora_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Una impresora de Windows (la lista que se le pregunta a Windows)
#[derive(Serialize, Clone, Debug)]
struct ImpresoraWindows {
    nombre: String,
    predeterminada: bool,
    /// Windows la tiene sin conexión (apagada, sin cable o «usar sin conexión»)
    desconectada: bool,
    /// No imprime en papel: guarda un PDF o un XPS, o es OneNote o el fax. No sale en las listas salvo con su interruptor
    virtual_: bool,
}

// ── Ajustes en %APPDATA%\Impresión Z-B\config.json ──
fn carpeta() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("Impresión Z-B")
}
fn leer_config() -> Config {
    std::fs::read_to_string(carpeta().join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn guardar_en_disco(c: &Config) {
    let _ = std::fs::create_dir_all(carpeta());
    let _ = std::fs::write(carpeta().join("config.json"), serde_json::to_string_pretty(c).unwrap_or_default());
}

fn carpeta_historial() -> PathBuf {
    carpeta().join("historial")
}
fn ruta_pdf(ms: u64) -> PathBuf {
    carpeta_historial().join(format!("{}.pdf", ms))
}
fn leer_historial() -> Vec<Trabajo> {
    std::fs::read_to_string(carpeta().join("historial.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn guardar_historial(h: &[Trabajo]) {
    let _ = std::fs::create_dir_all(carpeta());
    let _ = std::fs::write(carpeta().join("historial.json"), serde_json::to_string(h).unwrap_or_default());
}
/// Lo que pasa de «dias» (o de 5000 trabajos) se quita. Devuelve los que se han quitado, para borrar sus PDF.
/// Ej.: con 30 días, una etiqueta del 1 de noviembre desaparece el 2 de diciembre
fn podar(h: &mut Vec<Trabajo>, dias: u32, ahora: u64) -> Vec<Trabajo> {
    let limite = ahora.saturating_sub(dias.max(1) as u64 * 24 * 3600 * 1000);
    let (quedan, fuera): (Vec<Trabajo>, Vec<Trabajo>) = h.drain(..).partition(|t| t.ms >= limite);
    *h = quedan;
    let mut fuera = fuera;
    if h.len() > 5000 {
        fuera.extend(h.split_off(5000));
    }
    fuera
}
fn nuevo_numero(e: &Estado) -> u64 {
    let mut u = coger(&e.ultimo);
    let n = ahora_ms().max(*u + 1);
    *u = n;
    n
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

fn lista_impresoras() -> Vec<ImpresoraWindows> {
    let s = powershell("Get-CimInstance Win32_Printer -Property Name,Default,WorkOffline,PrinterStatus,PortName | ForEach-Object { $_.Name + '|' + $_.Default + '|' + $_.WorkOffline + '|' + $_.PrinterStatus + '|' + $_.PortName }").unwrap_or_default();
    leer_impresoras(&s)
}

/// «Zebra ZD421|False|False|3|USB001» por línea (nombre, predeterminada, sin conexión, estado, puerto) → las impresoras.
/// El estado 7 de Windows es «sin conexión». Las de mentira se reconocen por su puerto o su nombre
fn leer_impresoras(s: &str) -> Vec<ImpresoraWindows> {
    s.lines()
        .filter_map(|l| {
            let mut p = l.trim().rsplitn(5, '|');
            let puerto = p.next()?.trim().to_uppercase();
            let estado = p.next()?.trim().to_string();
            let fuera = p.next()?.trim() == "True";
            let def = p.next()?.trim() == "True";
            let nombre = p.next()?.trim().to_string();
            let n = nombre.to_uppercase();
            let virtual_ = ["PORTPROMPT:", "XPSPORT:", "NUL:", "SHRFAX:", "FILE:"].contains(&puerto.as_str())
                || ["PDF", "XPS", "ONENOTE", "FAX"].iter().any(|x| n.contains(x));
            Some(ImpresoraWindows { nombre, predeterminada: def, desconectada: fuera || estado == "7", virtual_ })
        })
        .filter(|i| !i.nombre.is_empty())
        .collect()
}

/// Las impresoras recordadas; si aún no se han buscado (o se pide), se buscan ahora y se recuerdan
fn impresoras_de(e: &Estado, otra_vez: bool) -> Vec<ImpresoraWindows> {
    if !otra_vez {
        if let Some(l) = coger(&e.impresoras).clone() {
            return l;
        }
    }
    let l = lista_impresoras();
    *coger(&e.impresoras) = Some(l.clone());
    l
}

// ── Escuchar a Windows: un aparato que se enciende o se apaga ──
// Cuando se enciende o se apaga la Zebra (o se enchufa o se quita su cable), Windows avisa a todas las ventanas con
// WM_DEVICECHANGE. Una ventana invisible, solo para eso, lo recoge y se vuelven a mirar las impresoras: la ventana del
// programa pasa de «Sin conexión» a «Lista para imprimir» al momento, sin preguntar cada rato. Ej.: Pompi enciende la
// Zebra → en un par de segundos, «Lista para imprimir»
const WM_DEVICECHANGE: u32 = 0x0219;
const DBT_DEVNODES_CHANGED: usize = 0x0007;
static AVISO_APARATO: std::sync::OnceLock<Mutex<std::sync::mpsc::Sender<()>>> = std::sync::OnceLock::new();

fn escuchar_aparatos(app: AppHandle, estado: Arc<Estado>) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    if AVISO_APARATO.set(Mutex::new(tx)).is_err() {
        return;
    }
    std::thread::spawn(|| unsafe { ventana_invisible() });
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            // Windows avisa varias veces seguidas y tarda un poco en marcarla «sin conexión»: se mira a los 1,5 s y a los 5 s
            for espera in [1500u64, 3500] {
                std::thread::sleep(std::time::Duration::from_millis(espera));
                while rx.try_recv().is_ok() {}
                let l = impresoras_de(&estado, true);
                let _ = app.emit("impresoras", &l);
            }
        }
    });
}

unsafe extern "system" fn al_mensaje(
    h: windows_sys::Win32::Foundation::HWND,
    m: u32,
    w: windows_sys::Win32::Foundation::WPARAM,
    l: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    if m == WM_DEVICECHANGE && w == DBT_DEVNODES_CHANGED {
        if let Some(tx) = AVISO_APARATO.get() {
            let _ = coger(tx).send(());
        }
    }
    windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, w, l)
}

/// Una ventana de Windows que nunca se enseña: solo recibe los avisos de aparatos. Tiene que ser de primer nivel (no
/// «solo mensajes»), porque el aviso de aparatos va a todas las ventanas de primer nivel
unsafe fn ventana_invisible() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let clase: Vec<u16> = "ImpresionZBAparatos\0".encode_utf16().collect();
    let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(al_mensaje);
    wc.hInstance = inst;
    wc.lpszClassName = clase.as_ptr();
    RegisterClassW(&wc);
    let h = CreateWindowExW(0, clase.as_ptr(), clase.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
    if h.is_null() {
        return;
    }
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

/// Lo más que se espera a que una impresora acepte un trabajo (apagada o sin papel, SumatraPDF se quedaría esperando)
const ESPERA_MAX: u64 = 60;

/// Espera a que acabe el programa, como mucho «max»; si no, lo cierra y da el error. true = acabó bien
fn esperar(mut hijo: std::process::Child, max: std::time::Duration) -> Result<bool, String> {
    let fin = std::time::Instant::now() + max;
    loop {
        match hijo.try_wait() {
            Ok(Some(st)) => return Ok(st.success()),
            Ok(None) if std::time::Instant::now() >= fin => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err(format!("La impresora no responde en {} s: ¿está encendida, con papel y conectada?", max.as_secs()));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(80)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Los PDF que hubieran quedado en la carpeta temporal de otras veces (el programa cerrado a medias): fuera al arrancar
fn limpiar_temporales() {
    if let Ok(d) = std::fs::read_dir(std::env::temp_dir()) {
        for e in d.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("izb-") && n.ends_with(".pdf") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// SumatraPDF imprime un PDF en la impresora que se le diga, sin abrir nada. Se busca junto al programa o instalado.
fn sumatra() -> Option<PathBuf> {
    let mut sitios = vec![];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            // Va dentro del programa (bundle.resources): el instalador lo deja en «recursos», junto al programa
            sitios.push(d.join("recursos").join("SumatraPDF.exe"));
            sitios.push(d.join("SumatraPDF.exe"));
            sitios.push(d.join("resources").join("SumatraPDF.exe"));
        }
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        sitios.push(PathBuf::from(l).join("SumatraPDF").join("SumatraPDF.exe"));
    }
    sitios.push(PathBuf::from(r"C:\Program Files\SumatraPDF\SumatraPDF.exe"));
    sitios.into_iter().find(|p| p.exists())
}

fn imprimir_pdf(pdf: &[u8], impresora: &str, ajustes: &str) -> Result<String, String> {
    if impresora.is_empty() {
        return Err("No hay impresora elegida para esto: elígela en Impresión Z-B".into());
    }
    if pdf.len() < 5 || &pdf[0..5] != b"%PDF-" {
        return Err("Lo recibido no es un PDF".into());
    }
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let f = std::env::temp_dir().join(format!("izb-{}-{}.pdf", ahora_ms(), n));
    std::fs::write(&f, pdf).map_err(|e| format!("No se ha podido guardar el PDF: {}", e))?;
    let res = if let Some(s) = sumatra() {
        let r = Command::new(s)
            .args(["-print-to", impresora, "-silent", "-print-settings", ajustes])
            .arg(&f)
            .creation_flags(SIN_VENTANA)
            .spawn()
            .map_err(|e| e.to_string())
            .and_then(|hijo| esperar(hijo, std::time::Duration::from_secs(ESPERA_MAX)))
            .and_then(|ok| if ok { Ok("SumatraPDF".to_string()) } else { Err("SumatraPDF no ha podido imprimir".into()) })
            .and_then(|con| vigilar_cola(impresora, &f).map(|_| con));
        // SumatraPDF ya ha mandado el trabajo a Windows: el fichero ya no hace falta
        let _ = std::fs::remove_file(&f);
        return r;
    } else {
        // Sin SumatraPDF: el programa de PDF que tenga Windows (puede abrir su ventana un momento)
        let fq = f.to_string_lossy().replace('\'', "''");
        let iq = impresora.replace('\'', "''");
        powershell(&format!("Start-Process -FilePath '{}' -Verb PrintTo -ArgumentList '\"{}\"' -WindowStyle Hidden", fq, iq))
            .map(|_| "programa de PDF de Windows".to_string())
    };
    // Sin SumatraPDF, el programa de Windows lo lee a su ritmo: se borra al rato
    let borrar = f.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let _ = std::fs::remove_file(borrar);
    });
    res
}

/// Lo más que se mira la cola de Windows tras mandar un trabajo. Una impresora encendida lo saca en uno o dos segundos;
/// una de folios con varias hojas puede tardar más, y seguir en la cola imprimiendo no es un fallo
const VIGILAR_COLA: u32 = 8;

/// Que SumatraPDF se lo pase a Windows no quiere decir que salga: con la impresora apagada el trabajo se queda en la
/// cola («Normal») y la impresora sale «sin conexión». Se mira la cola unos segundos: si el trabajo se va, ha salido; si
/// la impresora está sin conexión o el trabajo en error, se quita de la cola (para que no salga solo al encenderla, si
/// mientras tanto se imprimió con el diálogo) y se dice por qué. Ej.: Zebra apagada → «La impresora está apagada…»
fn vigilar_cola(impresora: &str, f: &std::path::Path) -> Result<(), String> {
    let doc = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let script = format!(
        "$n='{}'; $d='*{}'; $fin=(Get-Date).AddSeconds({}); while ($true) {{ \
         $j = Get-PrintJob -PrinterName $n -ErrorAction SilentlyContinue | Where-Object {{ $_.DocumentName -like $d }}; \
         if (-not $j) {{ 'ok'; break }}; \
         $p = Get-CimInstance Win32_Printer | Where-Object Name -eq $n; \
         $fuera = $p.WorkOffline -or $p.PrinterStatus -eq 7; \
         $mal = [string]$j.JobStatus -match 'Error|Offline|PaperOut|Blocked|UserIntervention'; \
         if ($fuera -or $mal) {{ $j | Remove-PrintJob -ErrorAction SilentlyContinue; if ($fuera) {{ 'apagada' }} else {{ 'error' }}; break }}; \
         if ((Get-Date) -gt $fin) {{ 'ok'; break }}; Start-Sleep -Milliseconds 400 }}",
        impresora.replace('\'', "''"),
        doc.replace('\'', "''"),
        VIGILAR_COLA
    );
    // Si no se puede mirar la cola (PowerShell no responde), como antes: se da por mandado
    veredicto_cola(&powershell(&script).unwrap_or_else(|_| "ok".into()))
}

/// Lo que ha dicho la cola, en palabras. Ej.: «apagada» → Err(«La impresora está apagada o desconectada…»)
fn veredicto_cola(salida: &str) -> Result<(), String> {
    match salida.trim() {
        "apagada" => Err("La impresora está apagada o desconectada: enciéndela y vuelve a imprimir".into()),
        "error" => Err("La impresora tiene un error (sin papel, tapa abierta…): revísala y vuelve a imprimir".into()),
        _ => Ok(()),
    }
}

fn apuntar(app: &AppHandle, estado: &Estado, t: Trabajo) {
    let dias = coger(&estado.config).historial_dias;
    let fuera = {
        let mut h = coger(&estado.historial);
        h.insert(0, t.clone());
        let fuera = podar(&mut h, dias, ahora_ms());
        guardar_historial(&h);
        fuera
    };
    for v in fuera {
        let _ = std::fs::remove_file(ruta_pdf(v.ms));
    }
    let _ = app.emit("trabajo", &t);
}

/// Guarda el PDF del trabajo «ms» para la vista previa y reimprimir. Si no se puede, el trabajo sigue (sin vista previa)
fn guardar_pdf(ms: u64, pdf: &[u8]) -> bool {
    let _ = std::fs::create_dir_all(carpeta_historial());
    std::fs::write(ruta_pdf(ms), pdf).is_ok()
}

fn imprimir_tipo(app: &AppHandle, estado: &Estado, tipo: &str, nombre: &str, origen: &str, pdf: &[u8]) -> Result<String, String> {
    // La primera hoja de recogida (o los primeros códigos) que llega: desde ahora se ve en la ventana
    let nuevo = {
        let mut c = coger(&estado.config);
        let n = registrar_tipo(&mut c, tipo);
        if n {
            guardar_en_disco(&c);
        }
        n
    };
    if nuevo {
        let _ = app.emit("config", &*coger(&estado.config));
    }
    let (impresora, ajustes, visible) = {
        let c = coger(&estado.config);
        let (w, a) = impresora_de(&c, tipo);
        let v = impresora_para(&c, tipo).map(|i| nombre_de(&c, i)).unwrap_or_default();
        (w, a, v)
    };
    let ms = nuevo_numero(estado);
    let guardado = guardar_pdf(ms, pdf);
    // En fila: la segunda espera a que la primera esté en la impresora
    let r = {
        let _turno = coger(&estado.cola);
        imprimir_pdf(pdf, &impresora, &ajustes)
    };
    apuntar(
        app,
        estado,
        Trabajo {
            ms,
            tipo: tipo.into(),
            nombre: nombre.into(),
            origen: origen.into(),
            pdf: guardado,
            impresora: visible,
            ok: r.is_ok(),
            detalle: match &r {
                Ok(con) => format!("Impreso con {}", con),
                Err(e) => e.clone(),
            },
        },
    );
    r
}

// ── El servidor para la página ──
fn servidor(app: AppHandle, estado: Arc<Estado>) {
    let srv = match tiny_http::Server::http(("127.0.0.1", PUERTO)) {
        Ok(s) => s,
        Err(e) => {
            let _ = app.emit("servidor", format!("No se ha podido abrir el puerto {}: {}", PUERTO, e));
            return;
        }
    };
    for req in srv.incoming_requests() {
        let app = app.clone();
        let estado = estado.clone();
        std::thread::spawn(move || atender(req, &app, &estado));
    }
}

fn atender(mut req: tiny_http::Request, app: &AppHandle, estado: &Arc<Estado>) {
    {
        let origen = req.headers().iter().find(|h| h.field.equiv("Origin")).map(|h| h.value.to_string());
        let permitido = origen.as_deref().map(origen_permitido).unwrap_or(true);
        let cab = |r: tiny_http::Response<std::io::Cursor<Vec<u8>>>| {
            let mut r = r
                .with_header(tiny_http::Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap())
                .with_header(tiny_http::Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, OPTIONS").unwrap())
                .with_header(tiny_http::Header::from_bytes("Access-Control-Allow-Headers", "Content-Type").unwrap())
                .with_header(tiny_http::Header::from_bytes("Access-Control-Allow-Private-Network", "true").unwrap());
            if let Some(o) = &origen {
                if origen_permitido(o) {
                    r = r.with_header(tiny_http::Header::from_bytes("Access-Control-Allow-Origin", o.as_str()).unwrap());
                }
            }
            r
        };
        let json = |codigo: u16, v: serde_json::Value| cab(tiny_http::Response::from_data(v.to_string().into_bytes()).with_status_code(codigo));
        if !permitido {
            let _ = req.respond(json(403, serde_json::json!({"ok": false, "error": "Esta web no puede mandar a imprimir a Impresión Z-B"})));
            return;
        }
        let ruta = req.url().split('?').next().unwrap_or("").to_string();
        let metodo = req.method().clone();
        let resp = match (metodo, ruta.as_str()) {
            (tiny_http::Method::Options, _) => cab(tiny_http::Response::from_data(Vec::new()).with_status_code(204)),
            (tiny_http::Method::Get, "/estado") => json(200, estado_json(&coger(&estado.config))),
            (tiny_http::Method::Get, "/impresoras") => json(200, serde_json::json!({"ok": true, "impresoras": impresoras_de(estado, false)})),
            (tiny_http::Method::Post, "/imprimir") => {
                let mut cuerpo = String::new();
                let _ = req.as_reader().take(40 * 1024 * 1024).read_to_string(&mut cuerpo);
                match serde_json::from_str::<serde_json::Value>(&cuerpo) {
                    Ok(v) => {
                        let tipo = v["tipo"].as_str().unwrap_or("");
                        let nombre = v["nombre"].as_str().unwrap_or("Sin nombre");
                        let origen = v["origen"].as_str().unwrap_or("");
                        let pdf = base64::engine::general_purpose::STANDARD.decode(v["pdf"].as_str().unwrap_or(""));
                        if !TIPOS.contains(&tipo) {
                            json(400, serde_json::json!({"ok": false, "error": "El tipo tiene que ser «etiqueta», «codigos» u «hoja»"}))
                        } else {
                            match pdf {
                                Err(_) => json(400, serde_json::json!({"ok": false, "error": "El PDF no viene en base64"})),
                                Ok(b) => match imprimir_tipo(app, estado, tipo, nombre, origen, &b) {
                                    Ok(con) => json(200, serde_json::json!({"ok": true, "con": con})),
                                    Err(e) => json(500, serde_json::json!({"ok": false, "error": e})),
                                },
                            }
                        }
                    }
                    Err(_) => json(400, serde_json::json!({"ok": false, "error": "La petición no es JSON"})),
                }
            }
            // La prueba que pide Shipping desde «Ajustes de impresión»: la misma página que «Imprimir prueba» de la
            // ventana, por la impresora de ese tipo. Ej.: {"tipo":"etiqueta"} → sale por la Zebra y queda en el Historial
            (tiny_http::Method::Post, "/prueba") => {
                let mut cuerpo = String::new();
                let _ = req.as_reader().take(64 * 1024).read_to_string(&mut cuerpo);
                let v = serde_json::from_str::<serde_json::Value>(&cuerpo).unwrap_or_default();
                let tipo = v["tipo"].as_str().unwrap_or("etiqueta");
                let visible = {
                    let c = coger(&estado.config);
                    impresora_para(&c, tipo).map(|i| nombre_de(&c, i))
                };
                match (TIPOS.contains(&tipo), visible) {
                    (false, _) => json(400, serde_json::json!({"ok": false, "error": "El tipo tiene que ser «etiqueta», «codigos» u «hoja»"})),
                    (true, None) => json(500, serde_json::json!({"ok": false, "error": "No hay ninguna impresora elegida"})),
                    (true, Some(visible)) => match imprimir_tipo(app, estado, tipo, "Prueba de impresión", "Prueba", &pdf_prueba(tipo, &visible)) {
                        Ok(con) => json(200, serde_json::json!({"ok": true, "con": con})),
                        Err(e) => json(500, serde_json::json!({"ok": false, "error": e})),
                    },
                }
            }
            _ => json(404, serde_json::json!({"ok": false, "error": "No existe"})),
        };
        let _ = req.respond(resp);
    }
}

// ── Lo que llama la ventana ──
#[derive(Serialize)]
struct Resumen {
    config: Config,
    historial: Vec<Trabajo>,
    puerto: u16,
    sumatra: bool,
    version: String,
    /// La versión nueva que ya está esperando, si la hay
    nueva: Option<String>,
}

/// Donde se elige qué se imprime solo (Shipping › menú de la cuenta › Ajustes de impresión)
const AJUSTES_SHIPPING: &str = "https://shipping.z-bombilla.com/envio/ajustesImpresion";

/// Abre esos ajustes en el navegador predeterminado. Siempre la misma dirección: la ventana no puede abrir otras
#[tauri::command]
fn abrir_ajustes_shipping() -> Result<(), String> {
    std::process::Command::new("explorer").arg(AJUSTES_SHIPPING).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn leer_estado(e: State<Arc<Estado>>) -> Resumen {
    Resumen {
        config: coger(&e.config).clone(),
        historial: coger(&e.historial).clone(),
        puerto: PUERTO,
        sumatra: sumatra().is_some(),
        version: env!("CARGO_PKG_VERSION").into(),
        nueva: coger(&e.nueva).clone(),
    }
}

// ── Actualizaciones: las versiones firmadas de github.com/itttzbombi/impresion-zb ──
// Ej.: sale la 1.1.0 → al día siguiente, al encender el PC del almacén, el programa la ve y se instala sola antes de que
// llegue la primera etiqueta. Si se abre a mano, solo avisa («Versión 1.1.0 lista») y se instala al pulsar en el aviso
/// Mira si hay versión nueva. Ok(Some("1.1.0")) si la hay; Ok(None) si está al día
async fn mirar_version(app: &AppHandle) -> Result<Option<String>, String> {
    let u = app.updater().map_err(|e| e.to_string())?;
    let hay = u.check().await.map_err(|_| "No se ha podido comprobar: sin conexión con las versiones".to_string())?;
    Ok(hay.map(|x| x.version))
}

#[tauri::command]
async fn buscar_actualizacion(app: AppHandle, e: State<'_, Arc<Estado>>) -> Result<Option<String>, String> {
    let v = mirar_version(&app).await?;
    *coger(&e.nueva) = v.clone();
    Ok(v)
}

/// Baja la versión nueva y la instala: el programa se cierra, se actualiza y vuelve a abrirse solo
#[tauri::command]
async fn instalar_actualizacion(app: AppHandle) -> Result<(), String> {
    let u = app.updater().map_err(|e| e.to_string())?;
    let hay = u.check().await.map_err(|_| "No se ha podido comprobar: sin conexión con las versiones".to_string())?;
    match hay {
        Some(x) => x.download_and_install(|_, _| {}, || {}).await.map_err(|e| format!("No se ha podido actualizar: {}", e)),
        None => Err("Ya tienes la última versión".into()),
    }
}

/// Al arrancar y cada 6 horas. Con «Actualizarse sola» y abierto por Windows al encender, se instala sin preguntar
fn vigilar_versiones(app: AppHandle, estado: Arc<Estado>, al_encender: bool) {
    std::thread::spawn(move || {
        let mut primera = true;
        loop {
            // Al encender el PC, 20 s (internet aún no está); abierto a mano, al momento: el aviso de versión nueva sale
            // arriba en Inicio nada más abrirlo (lo que tarde GitHub en contestar, un segundo). Ej.: Pompi abre Impresión Z-B →
            // «Versión 1.0.3 lista». Si la ventana aún no escuchaba, lo lee de leer_estado («nueva») al cargar
            let espera = if !primera { 6 * 3600 } else if al_encender { 20 } else { 0 };
            std::thread::sleep(std::time::Duration::from_secs(espera));
            let sola = coger(&estado.config).actualizar_solo;
            if let Ok(v) = tauri::async_runtime::block_on(mirar_version(&app)) {
                *coger(&estado.nueva) = v.clone();
                if let Some(ver) = v {
                    let _ = app.emit("actualizacion", &ver);
                    if sola && primera && al_encender {
                        let _ = tauri::async_runtime::block_on(instalar_actualizacion(app.clone()));
                    }
                }
            }
            primera = false;
        }
    });
}

// Lo que tarda (preguntar a Windows por las impresoras, el registro, imprimir) va aparte, en segundo plano: si no, la
// ventana se queda congelada mientras tanto y parece que el programa se ha colgado (Alexis, 18/11)
/// Las recordadas al momento; con «otra_vez» (el botón «Buscar impresoras»), se le vuelve a preguntar a Windows
#[tauri::command]
async fn impresoras(e: State<'_, Arc<Estado>>, otra_vez: Option<bool>) -> Result<Vec<ImpresoraWindows>, String> {
    let estado = e.inner().clone();
    tauri::async_runtime::spawn_blocking(move || impresoras_de(&estado, otra_vez.unwrap_or(false))).await.map_err(|x| x.to_string())
}

#[tauri::command]
async fn guardar_config(e: State<'_, Arc<Estado>>, config: Config) -> Result<(), String> {
    let estado = e.inner().clone();
    tauri::async_runtime::spawn_blocking(move || guardar_config_ya(&estado, config)).await.map_err(|x| x.to_string())?
}

/// Guarda los ajustes. El registro de Windows («Arrancar con Windows») solo se toca si ha cambiado ese interruptor:
/// antes se escribía con cada opción y cada cambio congelaba un momento la ventana
fn guardar_config_ya(e: &Estado, config: Config) -> Result<(), String> {
    let cambia_arranque = coger(&e.config).arranque != config.arranque;
    if cambia_arranque && !poner_arranque(config.arranque) && config.arranque {
        return Err("No se ha podido poner Impresión Z-B al arrancar Windows".into());
    }
    guardar_en_disco(&config);
    *coger(&e.config) = config;
    Ok(())
}

/// Lo que Windows lanza al iniciar sesión lleva esta marca: así el programa sabe que no lo ha abierto una persona
const MARCA_ARRANQUE: &str = "--arranque";

/// Pone o quita Impresión Z-B del arranque de Windows (registro del usuario, «Run»). Ej.: "C:\…\impresion-zb.exe" --arranque
fn poner_arranque(si: bool) -> bool {
    let clave = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let r = if si {
        let exe = match std::env::current_exe() {
            Ok(x) => x,
            Err(_) => return false,
        };
        Command::new("reg").args(["add", clave, "/v", "Impresión Z-B", "/t", "REG_SZ", "/d"]).arg(format!("\"{}\" {}", exe.display(), MARCA_ARRANQUE))
            .arg("/f").creation_flags(SIN_VENTANA).status()
    } else {
        Command::new("reg").args(["delete", clave, "/v", "Impresión Z-B", "/f"]).creation_flags(SIN_VENTANA).status()
    };
    r.map(|s| s.success()).unwrap_or(false)
}

/// Empieza sin ventana solo si lo ha lanzado Windows al iniciar sesión y está marcado «Arrancar minimizado».
/// Ej.: el PC del almacén se enciende → solo el icono junto al reloj; Pompi lo abre desde Inicio → sale la ventana
fn empieza_escondido(args: &[String], c: &Config) -> bool {
    c.minimizado && args.iter().any(|a| a == MARCA_ARRANQUE)
}

/// Una página de prueba por la impresora «indice» (la de la tarjeta o la fila donde se pulsa «Imprimir prueba»), del
/// tamaño de lo que saca. Ej.: la Zebra pequeña, que saca códigos de barras, una de 70×40
#[tauri::command]
async fn imprimir_prueba(app: AppHandle, e: State<'_, Arc<Estado>>, indice: usize) -> Result<String, String> {
    let estado = e.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (windows, ajustes, visible, tipo) = {
            let c = coger(&estado.config);
            let i = c.impresoras.get(indice).ok_or("Esa impresora ya no está")?;
            let tipo = if c.varias { i.docs.first().cloned().unwrap_or_else(|| "etiqueta".into()) } else { "etiqueta".into() };
            (i.windows.clone(), i.opciones.ajustes(), nombre_de(&c, i), tipo)
        };
        let pdf = pdf_prueba(&tipo, &visible);
        let ms = nuevo_numero(&estado);
        let guardado = guardar_pdf(ms, &pdf);
        let r = {
            let _turno = coger(&estado.cola);
            imprimir_pdf(&pdf, &windows, &ajustes)
        };
        apuntar(&app, &estado, Trabajo {
            ms,
            tipo: tipo.clone(),
            nombre: "Prueba de impresión".into(),
            origen: "Prueba".into(),
            pdf: guardado,
            impresora: visible,
            ok: r.is_ok(),
            detalle: match &r {
                Ok(con) => format!("Impreso con {}", con),
                Err(e) => e.clone(),
            },
        });
        r
    })
    .await
    .map_err(|x| x.to_string())?
}

/// El PDF de un trabajo, en base64, para la vista previa (la ventana lo enseña con el visor de PDF de Windows)
#[tauri::command]
async fn leer_pdf(ms: u64) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::read(ruta_pdf(ms)).map(|b| base64::engine::general_purpose::STANDARD.encode(b)).map_err(|_| "Ya no está guardado".to_string())
    })
    .await
    .map_err(|x| x.to_string())?
}

/// Reimprime el trabajo «ms» por la impresora «indice» (o la de siempre) con «copias». Sale otra copia del mismo PDF:
/// no crea otro envío. Ej.: la etiqueta de Ana Ruiz, 2 copias por la Zebra del almacén
#[tauri::command]
async fn reimprimir(app: AppHandle, e: State<'_, Arc<Estado>>, ms: u64, indice: Option<usize>, copias: Option<u32>) -> Result<String, String> {
    let estado = e.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let t = coger(&estado.historial).iter().find(|t| t.ms == ms).cloned().ok_or("Ese trabajo ya no está en el historial")?;
        let pdf = std::fs::read(ruta_pdf(ms)).map_err(|_| "Su PDF ya no está guardado".to_string())?;
        let (windows, ajustes, visible) = {
            let c = coger(&estado.config);
            let i = match indice {
                Some(k) => c.impresoras.get(k),
                None => impresora_para(&c, &t.tipo),
            }
            .ok_or("Esa impresora ya no está")?;
            let mut o = i.opciones.clone();
            if let Some(n) = copias {
                o.copias = n.clamp(1, 20);
            }
            (i.windows.clone(), o.ajustes(), nombre_de(&c, i))
        };
        let nuevo = nuevo_numero(&estado);
        let guardado = guardar_pdf(nuevo, &pdf);
        let r = {
            let _turno = coger(&estado.cola);
            imprimir_pdf(&pdf, &windows, &ajustes)
        };
        apuntar(&app, &estado, Trabajo {
            ms: nuevo,
            tipo: t.tipo.clone(),
            nombre: t.nombre.clone(),
            origen: "Reimprimir".into(),
            impresora: visible,
            ok: r.is_ok(),
            detalle: match &r {
                Ok(con) => format!("Impreso con {}", con),
                Err(e) => e.clone(),
            },
            pdf: guardado,
        });
        r
    })
    .await
    .map_err(|x| x.to_string())?
}

fn mostrar(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    // La ventana mira al momento las impresoras y, si hace rato, si hay versión nueva
    let _ = app.emit("abierta", ());
}

/// Si la ventana está a la vista: escondida junto al reloj, no se le pregunta a Windows por las impresoras cada 5 s
#[tauri::command]
fn ventana_visible(app: AppHandle) -> bool {
    app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

fn main() {
    let config = leer_config();
    let mut historial = leer_historial();
    for v in podar(&mut historial, config.historial_dias, ahora_ms()) {
        let _ = std::fs::remove_file(ruta_pdf(v.ms));
    }
    let ultimo = historial.first().map(|t| t.ms).unwrap_or(0);
    let compartido = Arc::new(Estado {
        config: Mutex::new(config),
        historial: Mutex::new(historial),
        ultimo: Mutex::new(ultimo),
        impresoras: Mutex::new(None),
        cola: Mutex::new(()),
        nueva: Mutex::new(None),
    });
    let para_servidor = compartido.clone();
    // La ventana nace escondida (tauri.conf.json, "visible": false) y se enseña aquí, salvo al arrancar con Windows con
    // «Arrancar minimizado»: así no se ve un parpadeo de la ventana antes de esconderse
    let escondido = empieza_escondido(&std::env::args().collect::<Vec<_>>(), &coger(&compartido.config));
    let al_encender = std::env::args().any(|a| a == MARCA_ARRANQUE);
    let para_versiones = compartido.clone();
    let para_aparatos = compartido.clone();
    let con_arranque = coger(&compartido.config).arranque;
    // Al arrancar, en segundo plano: los PDF de otras veces fuera y las impresoras buscadas (la ventana ya las tiene al abrirla).
    // Y el arranque con Windows al día con «Arrancar con Windows»: encendido, con la marca --arranque (las 0.3.0 y
    // anteriores no la ponían) y la ruta del programa de ahora (por si se reinstaló en otro sitio); apagado, fuera. Ej.: se
    // reinstala quitando esa casilla → al abrirse borra su entrada y ya no sale al encender el PC
    let para_buscar = compartido.clone();
    std::thread::spawn(move || {
        poner_arranque(con_arranque);
        limpiar_temporales();
        impresoras_de(&para_buscar, true);
    });
    tauri::Builder::default()
        // Una sola copia: si se abre otra (el atajo, el menú Inicio), esa se cierra y se enseña la ventana de la que ya
        // estaba; solo una puede escuchar a Shipping (el 09/12 hubo dos y solo una recibía). La que lanza Windows al
        // encender el PC (--arranque) no la enseña. Tiene que ser el primer complemento
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == MARCA_ARRANQUE) {
                mostrar(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(compartido)
        .invoke_handler(tauri::generate_handler![leer_estado, impresoras, guardar_config, imprimir_prueba, leer_pdf, reimprimir, buscar_actualizacion, instalar_actualizacion, abrir_ajustes_shipping, ventana_visible])
        .setup(move |app| {
            let h = app.handle().clone();
            std::thread::spawn(move || servidor(h, para_servidor));
            vigilar_versiones(app.handle().clone(), para_versiones, al_encender);
            escuchar_aparatos(app.handle().clone(), para_aparatos);
            let abrir = MenuItem::with_id(app, "abrir", "Abrir Impresión Z-B", true, None::<&str>)?;
            let salir = MenuItem::with_id(app, "salir", "Salir de Impresión Z-B", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&abrir, &salir])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().expect("icono"))
                .tooltip("Impresión Z-B")
                .menu(&menu)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "abrir" => mostrar(app),
                    "salir" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        mostrar(tray.app_handle());
                    }
                })
                .build(app)?;
            if !escondido {
                mostrar(app.handle());
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            // Cerrar la ventana no cierra el programa: sigue junto al reloj, imprimiendo
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("Impresión Z-B no ha podido arrancar");
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::prueba::*;
    #[test]
    fn la_cola_dice_si_ha_salido() {
        // Lo que contesta el script de vigilar_cola: se fue de la cola (o se dejó de mirar) → bien; apagada o en error → el motivo
        assert!(veredicto_cola("ok\r\n").is_ok());
        assert!(veredicto_cola("").is_ok());
        assert!(veredicto_cola("apagada\r\n").unwrap_err().contains("apagada o desconectada"));
        assert!(veredicto_cola("error").unwrap_err().contains("sin papel"));
    }
    #[test]
    fn arranca_minimizado_solo_si_lo_lanza_windows() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut c = Config::default();
        // De fábrica, marcado: sin ventana al iniciar sesión en Windows; abierto a mano (sin la marca), con ventana
        assert!(empieza_escondido(&a(&["impresion-zb.exe", "--arranque"]), &c));
        assert!(!empieza_escondido(&a(&["impresion-zb.exe"]), &c));
        // Sin marcar: siempre con ventana
        c.minimizado = false;
        assert!(!empieza_escondido(&a(&["impresion-zb.exe", "--arranque"]), &c));
    }
    #[test]
    fn acepta_la_shipping_de_verdad_y_la_local() {
        // 17/11: la página Pedidos desplegada en local no podía imprimir: su dirección no estaba en la lista
        assert!(origen_permitido("https://shipping.z-bombilla.com"));
        assert!(origen_permitido("http://shipping.z-bombilla.local:8080"));
        assert!(!origen_permitido("https://otra-web.com"));
    }
    #[test]
    fn acepta_cualquier_web_local_de_z_bombilla_y_nada_mas() {
        // 11/12: Pedidos en prestashop.z-bombilla.local decía que el programa no estaba abierto
        for o in ["http://prestashop.z-bombilla.local:8080", "http://tiendas.z-bombilla.local:8080", "http://amazon.z-bombilla.local:8080", "http://a.b-c.z-bombilla.local:8080"] {
            assert!(origen_permitido(o), "{}", o);
        }
        for o in [
            "http://evil.com",
            "http://z-bombilla.local.evil.com:8080",
            "https://shipping.z-bombilla.local.evil.com",
            "http://z-bombilla.local:8080",
            "http://.z-bombilla.local:8080",
            "http://a..z-bombilla.local:8080",
            "http://evil.com@x.z-bombilla.local:8080",
            "http://evil.com/x.z-bombilla.local:8080",
            "https://shipping.z-bombilla.local:8080",
            "http://shipping.z-bombilla.local:8081",
            "http://shipping.z-bombilla.local",
        ] {
            assert!(!origen_permitido(o), "{}", o);
        }
    }
    #[test]
    fn el_pdf_de_prueba_es_un_pdf_bien_formado() {
        for tipo in TIPOS {
            let pdf = pdf_prueba(tipo, "Zebra ZD421 (prueba)");
            assert!(pdf.starts_with(b"%PDF-1.4"));
            assert!(pdf.ends_with(b"%%EOF\n"));
            // Byte a byte (el PDF es latin1): la tabla xref apunta justo al principio de cada objeto
            let busca = |de: usize, que: &[u8]| pdf[de..].windows(que.len()).position(|w| w == que).map(|p| p + de).unwrap();
            let xref = busca(0, b"xref\n");
            let sx = busca(0, b"startxref\n") + 10;
            let inicio: usize = String::from_utf8_lossy(&pdf[sx..]).lines().next().unwrap().parse().unwrap();
            assert_eq!(inicio, xref);
            let tabla = String::from_utf8_lossy(&pdf[xref..]).to_string();
            for (i, l) in tabla.lines().skip(3).take(5).enumerate() {
                let pos: usize = l[..10].parse().unwrap();
                assert!(pdf[pos..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "{}: objeto {} mal apuntado", tipo, i + 1);
            }
            // Y el contenido mide lo que dice su /Length
            let ini = busca(0, b"stream\n") + 7;
            let fin = busca(ini, b"endstream");
            let ln = busca(0, b"/Length ") + 8;
            let largo: usize = String::from_utf8_lossy(&pdf[ln..]).split_whitespace().next().unwrap().parse().unwrap();
            assert_eq!(largo, fin - ini, "{}: /Length no cuadra", tipo);
        }
    }
    fn tres() -> Config {
        let imp = |nombre: &str, windows: &str, docs: &[&str]| Impresora {
            nombre: nombre.into(),
            windows: windows.into(),
            docs: docs.iter().map(|d| d.to_string()).collect(),
            opciones: Opciones::default(),
        };
        Config {
            impresoras: vec![
                imp("Zebra del almacén", "ZDesigner ZD421", &["etiqueta"]),
                Impresora { opciones: Opciones { ajuste: "noscale".into(), ..Opciones::default() }, ..imp("Zebra pequeña", "ZDesigner ZD220", &["codigos"]) },
                imp("HP de la oficina", "HP LaserJet M404dn", &["hoja"]),
            ],
            varias: true,
            vistos: vec!["etiqueta".into(), "codigos".into(), "hoja".into()],
            ..Config::default()
        }
    }
    #[test]
    fn cada_tipo_va_a_su_impresora() {
        let c = tres();
        assert_eq!(impresora_de(&c, "etiqueta").0, "ZDesigner ZD421");
        assert_eq!(impresora_de(&c, "codigos"), ("ZDesigner ZD220".to_string(), "noscale,1x,monochrome,simplex".to_string()));
        assert_eq!(impresora_de(&c, "hoja").0, "HP LaserJet M404dn");
        assert_eq!(impresora_de(&c, "otra").0, "");
        // Sin «Varias impresoras», todo por la primera, aunque las otras sigan guardadas
        let una = Config { varias: false, ..tres() };
        assert_eq!(impresora_de(&una, "hoja").0, "ZDesigner ZD421");
        // Un tipo que no tiene ninguna, por la primera
        let mut sin = tres();
        sin.impresoras[2].docs.clear();
        assert_eq!(impresora_de(&sin, "hoja").0, "ZDesigner ZD421");
    }
    #[test]
    fn de_fabrica_una_impresora_y_solo_etiquetas() {
        let c = Config::default();
        assert_eq!(c.impresoras.len(), 1);
        assert!(!c.varias);
        assert_eq!(c.vistos, vec!["etiqueta".to_string()]);
        assert_eq!(c.modo, "simple");
        assert_eq!(c.tema, "claro");
        // Las opciones de fábrica: ajustar a la página, orientación automática, blanco y negro, una cara
        assert_eq!(c.impresoras[0].opciones.ajustes(), "fit,1x,monochrome,simplex");
        // Un fichero a medias toma lo de fábrica en lo que falte
        let medio: Config = serde_json::from_str(r#"{"impresoras":[{"windows":"Zebra ZD421"}],"tema":"oscuro"}"#).unwrap();
        assert_eq!(medio.impresoras[0].windows, "Zebra ZD421");
        assert_eq!(medio.impresoras[0].opciones.copias, 1);
        assert_eq!(medio.tema, "oscuro");
        // Un ajustes.json de antes, con los interruptores que ya no existen, se sigue leyendo
        let viejo: Config = serde_json::from_str(r#"{"auto_crear":false,"auto_reimprimir":true,"tema":"oscuro"}"#).unwrap();
        assert_eq!(viejo.tema, "oscuro");
    }
    #[test]
    fn la_primera_hoja_aparece_y_sale_por_la_primera() {
        // Solo etiquetas hasta ahora; llega la primera hoja de recogida
        let mut c = Config::default();
        assert!(registrar_tipo(&mut c, "hoja"));
        assert!(c.vistos.contains(&"hoja".to_string()));
        assert!(!registrar_tipo(&mut c, "hoja"));
        assert!(!registrar_tipo(&mut c, "otra"));
        // Con varias y nadie con los códigos: van a la primera
        let mut v = tres();
        v.vistos = vec!["etiqueta".into()];
        v.impresoras[1].docs.clear();
        assert!(registrar_tipo(&mut v, "codigos"));
        assert_eq!(v.impresoras[0].docs, vec!["etiqueta".to_string(), "codigos".to_string()]);
        // Si ya la tenía una, no se toca
        let mut w = tres();
        w.vistos = vec!["etiqueta".into()];
        assert!(registrar_tipo(&mut w, "hoja"));
        assert_eq!(w.impresoras[2].docs, vec!["hoja".to_string()]);
        assert_eq!(w.impresoras[0].docs, vec!["etiqueta".to_string()]);
    }
    #[test]
    fn shipping_ve_por_donde_sale_cada_cosa() {
        let e = estado_json(&tres());
        assert_eq!(e["programa"], "Impresión Z-B");
        assert_eq!(e["etiqueta"], "Zebra del almacén");
        assert_eq!(e["hoja"], "HP de la oficina");
        // Qué se imprime solo lo decide Shipping: el programa ya no lo cuenta
        assert!(e.get("auto").is_none());
        // Con una sola: el nombre de Windows
        let una = Config { impresoras: vec![Impresora { nombre: "Mi Zebra".into(), windows: "ZDesigner ZD421".into(), ..Impresora::default() }], ..Config::default() };
        assert_eq!(estado_json(&una)["etiqueta"], "ZDesigner ZD421");
    }
    /// Para mirarlas a ojo: `cargo test -- --ignored` deja las tres páginas de prueba en %TEMP%\izb-pruebas
    #[test]
    #[ignore]
    fn guardar_las_paginas_de_prueba_para_mirarlas() {
        let d = std::env::temp_dir().join("izb-pruebas");
        std::fs::create_dir_all(&d).unwrap();
        for (tipo, imp) in [("etiqueta", "NPIB5EE67 (HP LaserJet 200 color M251nw)"), ("codigos", "ZDesigner ZD220-203dpi"), ("hoja", "HP LaserJet M404dn")] {
            std::fs::write(d.join(format!("{}.pdf", tipo)), pdf_prueba_en(tipo, imp, "09/12/2026 · 13:25")).unwrap();
        }
    }
    #[test]
    fn los_nombres_largos_se_parten_sin_salirse() {
        // Las medidas: «Si lees esto, imprime bien.» en negrita de 15 mide 188,4 puntos (12561 milésimas)
        assert!((ancho_helvetica("Si lees esto, imprime bien.", 15.0, true) - 188.415).abs() < 0.01);
        // Un nombre largo cabe o se parte, pero ninguna línea se sale de los 243 puntos de la etiqueta
        for (t, tam) in [("NPIB5EE67 (HP LaserJet 200 color M251nw)", 11.0), ("Si ves las cuatro esquinas, la etiqueta sale centrada.", 8.5)] {
            let l = pdf_lineas(t, tam, false, 243.0);
            assert!(l.iter().all(|x| ancho_helvetica(x, tam, false) <= 243.0), "{:?}", l);
            assert_eq!(l.join(" "), t);
        }
        // Lo de la nota de la etiqueta ya cabe en una línea (antes, con el cálculo a ojo, bajaba a dos)
        assert_eq!(pdf_lineas("Si ves las cuatro esquinas, la etiqueta sale centrada.", 8.5, false, 243.0).len(), 1);
        // Una palabra larguísima se parte en trozos que caben
        let larga = pdf_lineas(&"W".repeat(60), 11.0, false, 243.0);
        assert!(larga.len() >= 3 && larga.iter().all(|x| ancho_helvetica(x, 11.0, false) <= 243.0));
        // Los números del PDF, sin ceros de más
        assert_eq!(pdf_num(198.0), "198");
        assert_eq!(pdf_num(12.5), "12.5");
        assert_eq!(pdf_num(-0.001), "0");
    }
    #[test]
    fn la_prueba_de_codigos_es_de_70x40() {
        let txt: String = pdf_prueba("codigos", "Zebra GK420").iter().map(|&b| b as char).collect();
        assert!(txt.contains("/MediaBox [0 0 198 113]"));
    }
    #[test]
    fn lee_las_impresoras_de_windows() {
        let l = leer_impresoras("ZDesigner ZD421-203dpi ZPL|False|False|3|USB001\r\nHP LaserJet | True|True|3|IP_10.0.0.9\r\n\r\n|True|False|3|USB002\r\nraro sin barra\r\nMicrosoft Print to PDF|False|False|3|PORTPROMPT:\r\nOneNote (Desktop)|False|False|3|nul:\r\nZebra pequeña|False|False|7|USB003");
        assert_eq!(l.len(), 5);
        assert_eq!(l[0].nombre, "ZDesigner ZD421-203dpi ZPL");
        assert!(!l[0].predeterminada && !l[0].desconectada && !l[0].virtual_);
        assert_eq!(l[1].nombre, "HP LaserJet");
        assert!(l[1].predeterminada && l[1].desconectada);
        assert!(l[2].virtual_ && l[3].virtual_);
        // Estado 7 de Windows: sin conexión
        assert!(l[4].desconectada && !l[4].virtual_);
    }
    #[test]
    fn el_historial_se_poda_por_dias() {
        let dia = 24 * 3600 * 1000u64;
        let ahora = 100 * dia;
        let t = |ms: u64| Trabajo { ms, nombre: format!("{}", ms), ..Trabajo::default() };
        let mut h = vec![t(ahora - dia), t(ahora - 10 * dia), t(ahora - 31 * dia), t(ahora - 40 * dia)];
        let fuera = podar(&mut h, 30, ahora);
        assert_eq!(h.len(), 2);
        assert_eq!(fuera.len(), 2);
        assert_eq!(fuera[0].ms, ahora - 31 * dia);
        // Se lee lo que se guardó, también un trabajo de antes sin «origen» ni «pdf»
        let viejo: Trabajo = serde_json::from_str(r#"{"ms":5,"tipo":"etiqueta","nombre":"x","impresora":"Zebra","ok":true,"detalle":""}"#).unwrap();
        assert!(!viejo.pdf && viejo.origen.is_empty());
    }
    #[test]
    fn una_impresora_colgada_no_cuelga_el_programa() {
        // Un programa que tarda más de lo permitido: se cierra y da el error (antes, el programa se quedaba esperando siempre)
        let hijo = Command::new("ping").args(["-n", "6", "127.0.0.1"]).creation_flags(SIN_VENTANA).spawn().unwrap();
        let t = std::time::Instant::now();
        let r = esperar(hijo, std::time::Duration::from_secs(1));
        assert!(r.is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(4));
        let hijo = Command::new("cmd").args(["/C", "exit 0"]).creation_flags(SIN_VENTANA).spawn().unwrap();
        assert_eq!(esperar(hijo, std::time::Duration::from_secs(10)), Ok(true));
    }
    #[test]
    fn un_cerrojo_roto_no_bloquea() {
        let m = Arc::new(Mutex::new(5));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("fallo con el cerrojo cogido");
        })
        .join();
        assert_eq!(*coger(&m), 5);
    }
    #[test]
    fn sin_impresora_no_imprime() {
        assert!(imprimir_pdf(b"%PDF-1.4 x", "", "noscale").is_err());
        assert!(imprimir_pdf(b"hola", "Zebra", "noscale").is_err());
    }
    #[test]
    fn las_opciones_se_traducen_a_sumatra() {
        let o = Opciones { copias: 2, ajuste: "fit".into(), orientacion: "landscape".into(), color: "monochrome".into(), caras: "duplex".into() };
        assert_eq!(o.ajustes(), "fit,2x,monochrome,duplex,landscape");
        // Lo raro no pasa: vuelve a lo de fábrica
        let raro = Opciones { copias: 999, ajuste: "x; del".into(), orientacion: "".into(), color: "?".into(), caras: "".into() };
        assert_eq!(raro.ajustes(), "fit,20x,monochrome,simplex");
    }
}
