# Compositor de LibilOS

Dibuja la pantalla del teléfono: una app a la vez, y la Shell por encima. Rust y [Smithay](https://github.com/Smithay/smithay).

- `estado.rs`: ventanas, capas, enfoque y menús. `pantalla.rs`: panel (DRM, GBM, GPU) o pantalla virtual en memoria.
- `entrada.rs`: dedos, ratón y teclado. `dibujo.rs`: orden de dibujo y capturas.
- `protocolos.rs` y `virtual_.rs`: lo que usa la Shell y Smithay no trae (lista de ventanas, copia de pantalla, energía, giro y ratón virtual).

Uso: `libilos-compositor [-C config.ini] -E ORDEN`. La configuración usa `[output:NOMBRE]` con `mode`, `scale` y `rotate`.
`WLR_BACKENDS=headless` elige la pantalla virtual.

## Pruebas

- `COMPOSITOR=propio bash build/image/ensayo.sh system/shell …` repite cualquier recorrido sobre él.
- `pruebas/panel.sh`: ruta del panel con el módulo `vkms`, `seatd` y un dedo creado con `uinput`.
- `pruebas/energia.sh`: la Shell sobre esa misma ruta; apaga, enciende y abre el menú con un botón simulado.

## Estado

Pasa los recorridos de la Shell en pantalla virtual y la prueba de panel simulada. **Aún no se ha encendido en el teléfono** (prueba temporal: `build/image/telefono/compositor.sh`), así
que allí se sigue usando `phoc`. Falta: arrastrar entre apps, varias pantallas y sacar el video directo por hardware.
