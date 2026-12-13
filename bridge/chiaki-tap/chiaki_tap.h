#ifndef CHIAKI_TAP_H
#define CHIAKI_TAP_H

#include <libavutil/frame.h>

#ifdef __cplusplus
extern "C" {
#endif

// Non prende possesso del frame: lo copia (o ne prende un riferimento) se è il momento di un nuovo frame.
void chiaki_tap_push(const AVFrame *frame);

// Audio decodificato (opus → s16 interlacciato), chiamati dal thread audio di chiaki-ng prima del volume
// e della coda SDL. `frames` = campioni per canale.
void chiaki_tap_audio_settings(unsigned channels, unsigned rate);
void chiaki_tap_audio_push(const int16_t *buf, size_t frames);

#ifdef __cplusplus
}
#endif

#endif
