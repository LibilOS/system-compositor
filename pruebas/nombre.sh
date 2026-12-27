#!/bin/sh
# Genera datos/nombre.gray (440x120, gris) con la letra de LibilOS. En el sistema de compilación, desde system/compositor.
ffmpeg -v error -y -f lavfi -i color=black:s=440x120 -vf "drawtext=fontfile=../shell/fuentes/Gabarito.ttf:text=LibilOS:fontsize=92:fontcolor=white:x=(w-tw)/2:y=(h-ascent+descent)/2-10" -frames:v 1 -pix_fmt gray -f rawvideo datos/nombre.gray
