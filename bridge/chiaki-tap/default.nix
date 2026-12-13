# chiaki-ng di nixpkgs con chiaki-tap (bridge/chiaki-tap/chiaki_tap.c). Il binario resta `chiaki`; la patch non fa
# nulla senza CHIAKI_TAP (video) e CHIAKI_TAP_AUDIO (PCM), quindi lo stesso pacchetto va bene anche fuori da Ludus.
{ chiaki-ng }:

chiaki-ng.overrideAttrs (old: {
  pname = "chiaki-ng-tap";
  # substituteInPlace --replace-fail: un aggiornamento di chiaki-ng che sposta i punti d'aggancio rompe
  # la build invece di dare un binario senza tap.
  postPatch = (old.postPatch or "") + ''
    cp ${./chiaki_tap.c} gui/src/chiaki_tap.c
    cp ${./chiaki_tap.h} gui/include/chiaki_tap.h
    substituteInPlace gui/CMakeLists.txt \
      --replace-fail '	src/qmlbackend.cpp' '	src/qmlbackend.cpp
	src/chiaki_tap.c' \
      --replace-fail 'target_include_directories(chiaki PRIVATE include)' 'target_include_directories(chiaki PRIVATE include)
find_package(PkgConfig REQUIRED)
pkg_check_modules(CHIAKI_TAP_SWS REQUIRED IMPORTED_TARGET libswscale)
target_link_libraries(chiaki PkgConfig::CHIAKI_TAP_SWS)'
    substituteInPlace gui/src/qmlbackend.cpp \
      --replace-fail '#include "qmlbackend.h"' '#include "qmlbackend.h"
#include "chiaki_tap.h"' \
      --replace-fail '        if (frame.recovered)
            pending_recovered_frame.storeRelaxed(1);' '        chiaki_tap_push(frame.frame);
        if (frame.recovered)
            pending_recovered_frame.storeRelaxed(1);'
    # Audio (DB.9): PCM decodificato prima del volume e della coda SDL.
    substituteInPlace gui/src/streamsession.cpp \
      --replace-fail '#include <streamsession.h>' '#include <streamsession.h>
#include "chiaki_tap.h"' \
      --replace-fail '	StreamSessionPrivate::InitAudio(session, channels, rate);' '	chiaki_tap_audio_settings(channels, rate);
	StreamSessionPrivate::InitAudio(session, channels, rate);' \
      --replace-fail '	StreamSessionPrivate::PushAudioFrame(session, buf, samples_count);' '	chiaki_tap_audio_push(buf, samples_count);
	StreamSessionPrivate::PushAudioFrame(session, buf, samples_count);'
  '';
})
