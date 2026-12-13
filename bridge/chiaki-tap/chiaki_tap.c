// chiaki-tap: copia i frame decodificati di chiaki-ng su una FIFO come BGRx grezzi di dimensione fissa,
// lo stesso formato che ludusd legge da wf-recorder (crates/ludus-sense/src/source.rs). Così la
// percezione non dipende dal compositor (Hyprland non disegna i workspace non visibili) e non serve
// un'uscita headless né una seconda cattura dello schermo.
//
// Attivo solo con CHIAKI_TAP=<percorso della FIFO>; CHIAKI_TAP_SIZE=LxA (1280x720), CHIAKI_TAP_FPS (30).
// Il thread del decoder fa solo il limite di frequenza e, per i frame hardware, la copia in memoria
// (la superficie va restituita subito al pool del decoder); conversione e scrittura stanno in un thread
// proprio, con un solo posto: se il lettore è lento il frame vecchio viene sostituito, mai accodato.

#include "chiaki_tap.h"

#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <libavutil/frame.h>
#include <libavutil/hwcontext.h>
#include <libswscale/swscale.h>

static pthread_once_t once = PTHREAD_ONCE_INIT;
static int enabled;
static char path[4096];
static int out_w = 1280, out_h = 720;
static int64_t period_ns;
static int64_t last_ns;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static AVFrame *slot;

static int64_t now_ns(void)
{
	struct timespec ts;
	clock_gettime(CLOCK_MONOTONIC, &ts);
	return (int64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static int write_all(int fd, const uint8_t *buf, size_t len)
{
	while(len > 0)
	{
		ssize_t n = write(fd, buf, len);
		if(n < 0)
		{
			if(errno == EINTR)
				continue;
			return -1;
		}
		buf += n;
		len -= (size_t)n;
	}
	return 0;
}

static void *writer(void *arg)
{
	(void)arg;
	// SIGPIPE quando ludusd chiude la FIFO: bloccato solo qui, write() torna EPIPE e il resto di chiaki
	// mantiene il suo comportamento.
	sigset_t pipe_set;
	sigemptyset(&pipe_set);
	sigaddset(&pipe_set, SIGPIPE);
	pthread_sigmask(SIG_BLOCK, &pipe_set, NULL);

	size_t len = (size_t)out_w * out_h * 4;
	uint8_t *buf = malloc(len);
	struct SwsContext *sws = NULL;
	int fd = -1;
	for(;;)
	{
		pthread_mutex_lock(&lock);
		while(!slot)
			pthread_cond_wait(&ready, &lock);
		AVFrame *f = slot;
		slot = NULL;
		pthread_mutex_unlock(&lock);

		sws = sws_getCachedContext(sws, f->width, f->height, f->format, out_w, out_h, AV_PIX_FMT_BGR0,
				SWS_FAST_BILINEAR, NULL, NULL, NULL);
		if(sws && buf)
		{
			uint8_t *dst[4] = { buf };
			int stride[4] = { out_w * 4 };
			sws_scale(sws, (const uint8_t *const *)f->data, f->linesize, 0, f->height, dst, stride);
		}
		av_frame_free(&f);
		if(!sws || !buf)
			continue;

		// Bloccante: senza lettore il thread aspetta qui e i frame nel posto vengono sostituiti.
		if(fd < 0)
			fd = open(path, O_WRONLY | O_CLOEXEC);
		if(fd < 0)
			continue;
		if(write_all(fd, buf, len) < 0)
		{
			close(fd);
			fd = -1;
			struct timespec zero = { 0, 0 };
			while(sigtimedwait(&pipe_set, NULL, &zero) > 0)
				;
		}
	}
	return NULL;
}

static void init(void)
{
	const char *p = getenv("CHIAKI_TAP");
	if(!p || !*p || strlen(p) >= sizeof(path))
		return;
	strcpy(path, p);
	const char *size = getenv("CHIAKI_TAP_SIZE");
	if(size && sscanf(size, "%dx%d", &out_w, &out_h) != 2)
		out_w = 1280, out_h = 720;
	const char *fps = getenv("CHIAKI_TAP_FPS");
	int f = fps ? atoi(fps) : 30;
	period_ns = 1000000000LL / (f > 0 ? f : 30);

	struct stat st;
	if(stat(path, &st) < 0 && mkfifo(path, 0600) < 0)
	{
		fprintf(stderr, "chiaki-tap: mkfifo %s: %s\n", path, strerror(errno));
		return;
	}
	if(stat(path, &st) < 0 || !S_ISFIFO(st.st_mode))
	{
		fprintf(stderr, "chiaki-tap: %s non è una FIFO\n", path);
		return;
	}
	pthread_t t;
	if(pthread_create(&t, NULL, writer, NULL) != 0)
		return;
	pthread_detach(t);
	enabled = 1;
	fprintf(stderr, "chiaki-tap: %s %dx%d ogni %lld ms\n", path, out_w, out_h, (long long)(period_ns / 1000000));
}

void chiaki_tap_push(const AVFrame *frame)
{
	pthread_once(&once, init);
	if(!enabled || !frame)
		return;
	int64_t t = now_ns();
	// Tolleranza di un quarto di periodo: i frame arrivano ogni 16,7 ms (60 fps) con un po' di jitter e
	// un confronto stretto con 33,3 ms ne scarta uno su tre (misurati 23 fps invece di 30).
	if(t - last_ns < period_ns - period_ns / 4)
		return;
	last_ns = t;

	AVFrame *copy = av_frame_alloc();
	if(!copy)
		return;
	int err = frame->hw_frames_ctx ? av_hwframe_transfer_data(copy, frame, 0) : av_frame_ref(copy, frame);
	if(err < 0)
	{
		av_frame_free(&copy);
		return;
	}
	pthread_mutex_lock(&lock);
	av_frame_free(&slot);
	slot = copy;
	pthread_cond_signal(&ready);
	pthread_mutex_unlock(&lock);
}

// Audio: con CHIAKI_TAP_AUDIO=<FIFO> il PCM decodificato dello stream (s16le, 48 kHz stereo: ciò che ludusd
// legge con LUDUS_AUDIO=cmd) va sulla FIFO prima del volume e della coda SDL, quindi senza i suoni di altre app
// del PC né la latenza del mixer. Il thread audio di chiaki non deve mai aspettare: FIFO aperta e scritta
// O_NONBLOCK, a pezzi ≤ PIPE_BUF multipli di un frame (scritture atomiche: o tutto o EAGAIN, lo stream resta
// allineato); senza lettore (ENXIO) o con il lettore indietro (EAGAIN) il blocco si scarta.

#include <limits.h>

static pthread_once_t audio_once = PTHREAD_ONCE_INIT;
static char audio_path[4096];
static int audio_ok; // 1 = FIFO pronta e formato 48 kHz stereo
static int audio_fd = -1;
static int audio_sigpipe_blocked;

static void audio_init(void)
{
	const char *p = getenv("CHIAKI_TAP_AUDIO");
	if(!p || !*p || strlen(p) >= sizeof(audio_path))
		return;
	strcpy(audio_path, p);
	struct stat st;
	if(stat(audio_path, &st) < 0 && mkfifo(audio_path, 0600) < 0)
	{
		fprintf(stderr, "chiaki-tap: mkfifo %s: %s\n", audio_path, strerror(errno));
		return;
	}
	if(stat(audio_path, &st) < 0 || !S_ISFIFO(st.st_mode))
	{
		fprintf(stderr, "chiaki-tap: %s non è una FIFO\n", audio_path);
		return;
	}
	audio_ok = -1; // FIFO pronta, formato non ancora noto
}

void chiaki_tap_audio_settings(unsigned channels, unsigned rate)
{
	pthread_once(&audio_once, audio_init);
	if(!audio_ok)
		return;
	audio_ok = (channels == 2 && rate == 48000) ? 1 : -1;
	fprintf(stderr, "chiaki-tap: audio %s %u Hz %u canali%s\n", audio_path, rate, channels,
			audio_ok == 1 ? "" : " (non 48 kHz stereo: audio non inoltrato)");
}

void chiaki_tap_audio_push(const int16_t *buf, size_t frames)
{
	if(audio_ok != 1 || !buf)
		return;
	if(!audio_sigpipe_blocked)
	{
		// Lettore chiuso → EPIPE invece di SIGPIPE, solo in questo thread (come il writer video).
		sigset_t s;
		sigemptyset(&s);
		sigaddset(&s, SIGPIPE);
		pthread_sigmask(SIG_BLOCK, &s, NULL);
		audio_sigpipe_blocked = 1;
	}
	if(audio_fd < 0)
		audio_fd = open(audio_path, O_WRONLY | O_NONBLOCK | O_CLOEXEC);
	if(audio_fd < 0)
		return;
	const uint8_t *p = (const uint8_t *)buf;
	size_t len = frames * 4;
	const size_t chunk = (PIPE_BUF / 4) * 4;
	while(len > 0)
	{
		size_t n = len < chunk ? len : chunk;
		ssize_t w = write(audio_fd, p, n);
		if(w == (ssize_t)n)
		{
			p += n;
			len -= n;
			continue;
		}
		if(w < 0 && errno == EINTR)
			continue;
		if(w < 0 && errno == EAGAIN)
			return; // lettore indietro: il resto del blocco si scarta
		close(audio_fd);
		audio_fd = -1;
		struct timespec zero = { 0, 0 };
		sigset_t s;
		sigemptyset(&s);
		sigaddset(&s, SIGPIPE);
		while(sigtimedwait(&s, NULL, &zero) > 0)
			;
		return;
	}
}
