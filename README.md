# Impresión Z-B

**[Castellano](#castellano) · [English](#english)**

---

## Castellano

**Impresión Z-B** es el programa de impresión de [Shipping Z-B](https://shipping.z-bombilla.com). Imprime al momento, por tu impresora, lo que te manda Shipping: etiquetas de envío, códigos de barras y hojas de recogida. Así te ahorras el diálogo de imprimir de Chrome.

### Cómo funciona, con un ejemplo

1. En el almacén, Pompi crea un envío en **Shipping › Nuevo envío**.
2. Shipping le pasa la etiqueta a Impresión Z-B, que está abierto en ese mismo PC.
3. La etiqueta sale por la Zebra al momento, sin pulsar «Imprimir» y sin el diálogo de Chrome.
4. Si la Zebra está apagada, Impresión Z-B se lo dice a Shipping («La impresora está apagada o desconectada») y la etiqueta sale como siempre, con el diálogo de Chrome. No se pierde ninguna.

### Instalarlo

1. Descarga **[Instalar-Impresion-ZB.exe](https://github.com/itttzbombi/impresion-zb/releases/latest/download/Instalar-Impresion-ZB.exe)** y ábrelo.
2. Elige tu impresora, pulsa **«Imprimir prueba»** para ver que sale bien e instala.
3. En Shipping, abre el **menú de tu cuenta › Ajustes de impresión** y enciende **«Imprimir sola en este ordenador»**. La primera vez, Chrome pregunta si Shipping puede acceder a la red local: pulsa **«Permitir»**.

Funciona con Windows 10 y 11 (64 bits). No hace falta internet para imprimir, solo para las actualizaciones.

> **Windows avisa al abrir el instalador** («Windows protegió su PC») porque el instalador aún no está firmado. Pulsa **«Más información» › «Ejecutar de todas formas»**.

### Qué hace

- **Una impresora o varias.** De fábrica, todo sale por una. Con **Ajustes › «Varias impresoras»** puedes poner las etiquetas en la Zebra y las hojas en la impresora de folios, y ponerle nombre a cada una.
- **Comprueba que ha salido.** Si la impresora está apagada o en error, quita el trabajo de la cola de Windows (para que no salga repetido después) y avisa.
- **Ve la impresora al momento.** Al encenderla o apagarla, la ventana pasa sola de «Sin conexión» a «Lista para imprimir».
- **Historial** de los últimos 30 días, con vista previa de cada PDF y para volver a imprimirlo.
- **Página de prueba** en 10 × 15, 7 × 4 y A4.
- **Se queda junto al reloj** al cerrar la ventana. Puede arrancar con Windows, y solo puede haber una copia abierta.
- **Se actualiza solo.** Al encender el PC instala la versión nueva. Si lo abres a mano, te avisa arriba en Inicio con «Reiniciar y actualizar». Nunca se reinicia a mitad de una impresión.

### Seguridad

- Escucha **solo en tu PC** (`127.0.0.1:17710`): nadie de fuera puede mandarle nada.
- Solo acepta trabajos que vengan de Shipping Z-B. Cualquier otra web recibe un «no».
- Lo único que pide a internet son las versiones nuevas, a este repositorio. Las actualizaciones van firmadas y no se instala ninguna que no lleve nuestra firma.
- Tus ajustes se guardan en `%APPDATA%\Impresión Z-B`.

### Si algo no va

| Lo que pasa | Qué hacer |
|---|---|
| Shipping dice «No encuentro Impresión Z-B» | Ábrelo desde el menú Inicio. Si en Chrome pulsaste «Bloquear», pulsa el icono de la izquierda de la dirección › **Red local** › **Permitir**. |
| La ventana dice «Sin conexión» | Mira que la impresora esté encendida y con el cable puesto. |
| La etiqueta sale cortada o pequeña | En **Impresoras** (modo Avanzado), cambia **«Tamaño»**: «Ajustar a la página» o «Tamaño real». |

### Para quien lo programa

- **Hecho con** [Tauri 2](https://tauri.app) y Rust. La ventana es HTML y JavaScript, sin dependencias (`ui/`). El instalador propio está en `instalador/`.
- **Pruebas:** `cargo test` dentro de `src-tauri`.
- **Instalador:** `construir.bat` compila todo y deja `salida\Instalar Impresión Z-B.exe`. Para firmar las actualizaciones necesita la clave privada en `%USERPROFILE%\.tauri\impresion-zb.key`, que **nunca** entra en el repositorio.
- **Publicar una versión:** sube la versión en `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`, ejecuta `construir.bat` y crea la versión en GitHub con `Instalar-Impresion-ZB.exe`, `impresion-zb_X.Y.Z_x64-setup.exe`, su `.sig` y un `latest.json` con esa firma. Los nombres van sin tildes ni espacios: si no, GitHub los cambia y las actualizaciones fallan.
- **Lo que escucha** (`127.0.0.1:17710`): `GET /estado` (por qué impresora sale cada cosa y la versión), `GET /impresoras`, `POST /imprimir` (tipo, nombre, origen y PDF en base64) y `POST /prueba`. Solo atiende a Shipping (`https://shipping.z-bombilla.com`) y, para pruebas, a las webs desplegadas en local (`http://<algo>.z-bombilla.local:8080`); a cualquier otra web le contesta que no.

### Licencias

Impresión Z-B es un programa de **Z-Bombilla**. Incluye:

- **[SumatraPDF](https://github.com/sumatrapdfreader/sumatrapdf)** (`src-tauri/recursos/SumatraPDF.exe`), que lleva cada PDF a la impresora. Su licencia es la **GPLv3**: el texto completo va junto al programa ([`src-tauri/recursos/SumatraPDF-LICENCIA.txt`](src-tauri/recursos/SumatraPDF-LICENCIA.txt)) y su código está en su repositorio.
- Las letras **Poppins**, **Roboto** y **Barlow Condensed** (licencia OFL; el texto va junto a cada una).
- Los iconos **Bootstrap Icons** (licencia MIT).

---

## English

**Impresión Z-B** is the printing app for [Shipping Z-B](https://shipping.z-bombilla.com). It prints straight away whatever Shipping sends it (shipping labels, barcodes and pickup sheets) on your printer, skipping Chrome's print dialog.

### How it works, with an example

1. At the warehouse, Pompi creates a shipment in **Shipping › Nuevo envío**.
2. Shipping hands the label to Impresión Z-B, running on that same PC.
3. The label comes out of the Zebra straight away: no "Print" button, no Chrome dialog.
4. If the Zebra is switched off, Impresión Z-B tells Shipping ("the printer is off or disconnected") and the label is printed as usual, with Chrome's dialog. Nothing gets lost.

### Install

1. Download **[Instalar-Impresion-ZB.exe](https://github.com/itttzbombi/impresion-zb/releases/latest/download/Instalar-Impresion-ZB.exe)** and open it.
2. Pick your printer, press **"Imprimir prueba"** (print a test page) to check it, and install.
3. In Shipping, open **your account menu › Ajustes de impresión** and turn on **"Imprimir sola en este ordenador"**. The first time, Chrome asks whether Shipping may access the local network: press **"Allow"**.

Works on Windows 10 and 11 (64-bit). Printing needs no internet; only updates do.

> **Windows warns you when opening the installer** ("Windows protected your PC") because the installer is not signed yet. Press **"More info" › "Run anyway"**.

### What it does

- **One printer or several.** By default everything goes to one. With **Ajustes › "Varias impresoras"** you can send labels to the Zebra and sheets to the paper printer, and name each one.
- **Checks the page came out.** If the printer is off or in error, it removes the job from the Windows queue (so it won't print twice later) and says so.
- **Sees the printer instantly.** Switch it on or off and the window changes by itself between "Sin conexión" (offline) and "Lista para imprimir" (ready).
- **History** of the last 30 days, with a preview of each PDF and reprint.
- **Test page** in 10 × 15, 7 × 4 and A4.
- **Stays next to the clock** when you close the window. It can start with Windows, and only one copy can be open.
- **Updates itself.** When the PC starts it installs the new version. If you open it by hand, a notice at the top of Inicio offers "Reiniciar y actualizar" (restart and update). It never restarts in the middle of a print job.

### Security

- It listens **only on your PC** (`127.0.0.1:17710`): nobody outside can send it anything.
- It only accepts jobs from Shipping Z-B. Any other website gets a "no".
- The only thing it asks the internet for is new versions, from this repository. Updates are signed, and none is installed without our signature.
- Your settings live in `%APPDATA%\Impresión Z-B`.

### Troubleshooting

| What happens | What to do |
|---|---|
| Shipping says "No encuentro Impresión Z-B" (can't find it) | Open it from the Start menu. If you pressed "Block" in Chrome, click the icon left of the address › **Local network** › **Allow**. |
| The window says "Sin conexión" (offline) | Check the printer is on and its cable is plugged in. |
| The label is cut off or too small | In **Impresoras** (Advanced mode), change **"Tamaño"** (size): "Ajustar a la página" (fit to page) or "Tamaño real" (actual size). |

### For developers

- **Built with** [Tauri 2](https://tauri.app) and Rust. The window is plain HTML and JavaScript with no dependencies (`ui/`). The custom installer lives in `instalador/`.
- **Tests:** `cargo test` inside `src-tauri`.
- **Installer:** `construir.bat` builds everything and leaves `salida\Instalar Impresión Z-B.exe`. Signing updates needs the private key at `%USERPROFILE%\.tauri\impresion-zb.key`, which **never** goes into the repository.
- **Releasing:** bump the version in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, run `construir.bat`, and create the GitHub release with `Instalar-Impresion-ZB.exe`, `impresion-zb_X.Y.Z_x64-setup.exe`, its `.sig` and a `latest.json` holding that signature. File names must have no accents or spaces, or GitHub renames them and updates break.
- **What it listens to** (`127.0.0.1:17710`): `GET /estado` (which printer each document goes to, and the version), `GET /impresoras`, `POST /imprimir` (type, name, origin and base64 PDF) and `POST /prueba`. It only answers Shipping (`https://shipping.z-bombilla.com`) and, for testing, sites deployed locally (`http://<something>.z-bombilla.local:8080`); any other site is refused.

### Licences

Impresión Z-B is an app by **Z-Bombilla**. It includes:

- **[SumatraPDF](https://github.com/sumatrapdfreader/sumatrapdf)** (`src-tauri/recursos/SumatraPDF.exe`), which takes each PDF to the printer. It is licensed under the **GPLv3**: the full text ships with the app ([`src-tauri/recursos/SumatraPDF-LICENCIA.txt`](src-tauri/recursos/SumatraPDF-LICENCIA.txt)) and its source code is in its repository.
- The **Poppins**, **Roboto** and **Barlow Condensed** fonts (OFL licence; the text sits next to each one).
- **Bootstrap Icons** (MIT licence).
