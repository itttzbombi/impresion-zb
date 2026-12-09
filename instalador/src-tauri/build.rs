// Lee del programa (src-tauri/tauri.conf.json) su versión, su nombre y quién lo publica: el instalador estándar los usa
// para la carpeta, la clave del registro y los atajos, y la ventana enseña la versión.
// Ej.: «Impresión Z-B» 1.0.0 de «Z-Bombilla» → instala en %LOCALAPPDATA%\Impresión Z-B y apunta la carpeta en
// HKCU\Software\Z-Bombilla\Impresión Z-B
fn main() {
    let ruta = "../../src-tauri/tauri.conf.json";
    println!("cargo:rerun-if-changed={ruta}");
    let texto = std::fs::read_to_string(ruta).expect("No encuentro el tauri.conf.json del programa (src-tauri)");
    let c: serde_json::Value = serde_json::from_str(&texto).expect("El tauri.conf.json del programa no es JSON");
    for (var, valor) in [("IZB_VERSION", &c["version"]), ("IZB_PRODUCTO", &c["productName"]), ("IZB_EDITOR", &c["bundle"]["publisher"])] {
        let valor = valor.as_str().unwrap_or_else(|| panic!("Falta {var} en el tauri.conf.json del programa"));
        println!("cargo:rustc-env={var}={valor}");
    }
    tauri_build::build()
}
