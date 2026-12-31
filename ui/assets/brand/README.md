# Marca de Subtexto

SVG originales entregados por el propietario para la próxima versión:

- `Subtexto_07.svg`: símbolo cuadrado.
- `Subtexto_07_horizontal.svg`: marca horizontal.

La cabecera usa la marca horizontal en su proporción original y el símbolo en
anchuras reducidas. [El icono de la app](../icon.svg) usa la geometría y los colores
del símbolo sobre una base oscura para conservar el contraste en Windows y en
las pestañas del navegador.

Desde la raíz, regenerar el PNG y el ICO con la CLI de Tauri del proyecto:

```powershell
node scripts/tauri.cjs icon ui/assets/icon.svg --output test-output/brand-icons
Copy-Item -LiteralPath test-output/brand-icons/128x128.png -Destination ui/assets/icon.png
Copy-Item -LiteralPath test-output/brand-icons/icon.ico -Destination src-tauri/icons/icon.ico
```

Tauri usa los derivados para el ejecutable y la ventana. NSIS utiliza el mismo
ICO para el instalador y el desinstalador.
