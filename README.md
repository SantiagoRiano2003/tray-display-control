$proj = "$env:USERPROFILE\tray-display-control"
Set-Location $proj

@'
# tray-display-control

Utilidad ligera en Rust para la bandeja del sistema de Windows (Windows 10/11) para controlar el brillo y los parámetros de pantalla mediante DDC/CI, WMI y ajustes de gamma/LUT.

## Descarga e instalación

Descarga el instalador desde la sección **[Releases](https://github.com/SantiagoRiano2003/tray-display-control/releases/latest)**:

- **`TrayDisplayControl-Setup.exe`**: instalador para Windows.

## Compilación desde el código fuente

- [Rust](https://www.rust-lang.org/tools/install) (`stable-x86_64-pc-windows-msvc`)
- [Inno Setup 6](https://jrsoftware.org/isinfo.php)

```powershell
cargo build --release
ISCC.exe installer.iss
