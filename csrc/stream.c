// Plays a file from any point as fragmented MP4, converting only what it is told to. Timestamps
// are those of the file, so a player can put every piece where it belongs.
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/audio_fifo.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#else
#include <unistd.h>
#endif

typedef struct Out {
    AVFormatContext *in, *fmt;
    AVStream *iv, *ia, *ov, *oa;
    AVCodecContext *vd, *ve, *ad, *ae;
    SwsContext *sws;
    SwrContext *swr;
    AVAudioFifo *fifo;
    AVFrame *frame, *pic, *snd;
    AVPacket *pkt;
    int64_t origin, start, audio_next; // microseconds, microseconds, samples
    double piece, done;                // seconds: start of this fragment, latest video written
    int pieces;
    int64_t last[2];                   // latest timestamp written, per stream
} Out;

static int put(void *fd, const uint8_t *b, int n) {
    for (int at = 0; at < n;) {
        ssize_t w = write((int)(intptr_t)fd, b + at, n - at);
        if (w <= 0) return AVERROR(EPIPE);
        at += w;
    }
    return n;
}

// Sends what there is once it is worth sending. The first piece is small, so playing starts soon.
static int send_piece(Out *o, double t) {
    if (t > o->done) o->done = t;
    if (o->done - o->piece < (o->pieces < 4 ? 0.2 : 1.0)) return 0;
    o->piece = o->done;
    o->pieces++;
    int r = av_write_frame(o->fmt, NULL);
    avio_flush(o->fmt->pb);
    return r < 0 ? r : 0;
}

static int write_packet(Out *o, AVPacket *p, AVRational tb, AVStream *st) {
    int video = st == o->ov;
    double t = p->dts == AV_NOPTS_VALUE ? o->done : p->dts * av_q2d(tb);
    av_packet_rescale_ts(p, tb, st->time_base);
    p->stream_index = st->index;
    p->pos = -1;
    // Some files briefly run backwards, which MP4 can't express. Nudge those along.
    int64_t *last = &o->last[st->index];
    if (p->dts == AV_NOPTS_VALUE && p->pts != AV_NOPTS_VALUE) {
        // Matroska leaves the first ones out. They lie before the picture's own time by as many
        // pictures as the video may be out of order.
        AVRational fps = video ? av_guess_frame_rate(o->in, o->iv, NULL) : (AVRational){0, 1};
        p->dts = p->pts - (fps.num > 0 && fps.den > 0 ? av_rescale_q(o->iv->codecpar->video_delay, av_inv_q(fps), st->time_base) : 0);
    }
    if (p->dts == AV_NOPTS_VALUE || p->dts <= *last) p->dts = *last + 1;
    if (p->pts == AV_NOPTS_VALUE || p->pts < p->dts) p->pts = p->dts;
    *last = p->dts;
    if (p->duration <= 0 && video && o->ve) p->duration = av_rescale_q(1, av_inv_q(o->ve->framerate), st->time_base);
    int r = av_write_frame(o->fmt, p);
    av_packet_unref(p);
    if (r < 0) return r;
    return video || !o->ov ? send_piece(o, t) : 0;
}

static int encode(Out *o, AVCodecContext *e, AVFrame *f, AVStream *st) {
    int r = avcodec_send_frame(e, f);
    while (r >= 0) {
        if ((r = avcodec_receive_packet(e, o->pkt)) < 0) break;
        r = write_packet(o, o->pkt, e->time_base, st);
    }
    return r == AVERROR(EAGAIN) || r == AVERROR_EOF ? 0 : r;
}

static int64_t micros(Out *o, int64_t ts, AVStream *s) { return av_rescale_q(ts, s->time_base, AV_TIME_BASE_Q) - o->origin; }

static int video_frame(Out *o, AVFrame *f) {
    if (f->best_effort_timestamp == AV_NOPTS_VALUE) return 0;
    int64_t t = micros(o, f->best_effort_timestamp, o->iv);
    if (t < o->start) return 0;
    AVFrame *out = f;
    if (f->format != o->ve->pix_fmt || f->width != o->ve->width || f->height != o->ve->height) {
        o->sws = sws_getCachedContext(o->sws, f->width, f->height, f->format, o->ve->width, o->ve->height, o->ve->pix_fmt, SWS_BILINEAR, NULL, NULL, NULL);
        if (!o->sws) return AVERROR(EINVAL);
        av_frame_unref(o->pic);
        o->pic->width = o->ve->width; o->pic->height = o->ve->height; o->pic->format = o->ve->pix_fmt;
        int r = av_frame_get_buffer(o->pic, 0);
        if (r < 0 || (r = sws_scale(o->sws, (const uint8_t *const *)f->data, f->linesize, 0, f->height, o->pic->data, o->pic->linesize)) < 0) return r;
        out = o->pic;
    }
    out->pts = t;
    out->pict_type = AV_PICTURE_TYPE_NONE;
    return encode(o, o->ve, out, o->ov);
}

static int audio_out(Out *o, int all) {
    int size = o->ae->frame_size, r = 0;
    while (r >= 0 && av_audio_fifo_size(o->fifo) >= (all ? 1 : size)) {
        int n = FFMIN(size, av_audio_fifo_size(o->fifo));
        av_frame_unref(o->snd);
        o->snd->nb_samples = n; o->snd->format = o->ae->sample_fmt; o->snd->sample_rate = o->ae->sample_rate;
        av_channel_layout_copy(&o->snd->ch_layout, &o->ae->ch_layout);
        if ((r = av_frame_get_buffer(o->snd, 0)) < 0) break;
        av_audio_fifo_read(o->fifo, (void **)o->snd->data, n);
        o->snd->pts = o->audio_next;
        o->audio_next += n;
        r = encode(o, o->ae, o->snd, o->oa);
    }
    return r;
}

static int silence(Out *o, int64_t samples) {
    int r = 0;
    while (r >= 0 && samples > 0) {
        int n = FFMIN(samples, 4096);
        av_frame_unref(o->snd);
        o->snd->nb_samples = n; o->snd->format = o->ae->sample_fmt; o->snd->sample_rate = o->ae->sample_rate;
        av_channel_layout_copy(&o->snd->ch_layout, &o->ae->ch_layout);
        if ((r = av_frame_get_buffer(o->snd, 0)) < 0) return r;
        av_samples_set_silence(o->snd->data, 0, n, o->ae->ch_layout.nb_channels, o->ae->sample_fmt);
        if ((r = av_audio_fifo_write(o->fifo, (void **)o->snd->data, n)) < 0) return r;
        samples -= n;
        r = audio_out(o, 0);
    }
    return r;
}

static int audio_frame(Out *o, AVFrame *f) {
    int r;
    if (f->best_effort_timestamp == AV_NOPTS_VALUE) return 0;
    int64_t t = micros(o, f->best_effort_timestamp, o->ia), rate = o->ae->sample_rate;
    if (o->audio_next < 0 && t + av_rescale(f->nb_samples, AV_TIME_BASE, f->sample_rate) <= o->start) return 0;
    if (!o->swr) {
        if ((r = swr_alloc_set_opts2(&o->swr, &o->ae->ch_layout, o->ae->sample_fmt, o->ae->sample_rate, &f->ch_layout, f->format, f->sample_rate, 0, NULL)) < 0 || (r = swr_init(o->swr)) < 0) return r;
    }
    // Follow the file's clock if it jumps, instead of drifting away from the picture.
    int64_t at = av_rescale(t, o->ae->sample_rate, AV_TIME_BASE), expected = o->audio_next + av_audio_fifo_size(o->fifo);
    int64_t first = av_rescale(o->start, rate, AV_TIME_BASE), extra = 0;
    if (o->audio_next < 0) {
        // Sound has to begin exactly where the picture does: browsers wait for both. Some formats
        // come in long blocks, so cut off what is too early, or begin with silence.
        o->audio_next = first;
        extra = first - at;
        if ((r = silence(o, at - first)) < 0) return r;
    } else if (at - expected > rate / 10 && (r = silence(o, at - expected)) < 0) return r;
    uint8_t **buf = NULL;
    int max = swr_get_out_samples(o->swr, f->nb_samples), line;
    if ((r = av_samples_alloc_array_and_samples(&buf, &line, o->ae->ch_layout.nb_channels, max, o->ae->sample_fmt, 0)) < 0) return r;
    if ((r = swr_convert(o->swr, buf, max, (const uint8_t **)f->extended_data, f->nb_samples)) > 0) r = av_audio_fifo_write(o->fifo, (void **)buf, r);
    av_freep(&buf[0]); av_freep(&buf);
    if (r >= 0 && extra > 0) av_audio_fifo_drain(o->fifo, FFMIN(extra, av_audio_fifo_size(o->fifo)));
    return r < 0 ? r : audio_out(o, 0);
}

static int decode(Out *o, AVPacket *p, int video) {
    AVCodecContext *d = video ? o->vd : o->ad;
    if (video && p && p->pts != AV_NOPTS_VALUE) d->skip_frame = micros(o, p->pts, o->iv) < o->start ? AVDISCARD_NONREF : AVDISCARD_DEFAULT;
    int r = avcodec_send_packet(d, p);
    if (r == AVERROR_INVALIDDATA) return 0; // step over damage
    while (r >= 0) {
        if ((r = avcodec_receive_frame(d, o->frame)) < 0) break;
        r = video ? video_frame(o, o->frame) : audio_frame(o, o->frame);
        av_frame_unref(o->frame);
    }
    return r == AVERROR(EAGAIN) || r == AVERROR_EOF || r == AVERROR_INVALIDDATA ? 0 : r;
}

static int open_decoder(AVStream *s, AVCodecContext **d, int threads) {
    const AVCodec *c = avcodec_find_decoder(s->codecpar->codec_id);
    if (!c) return AVERROR_DECODER_NOT_FOUND;
    if (!(*d = avcodec_alloc_context3(c))) return AVERROR(ENOMEM);
    avcodec_parameters_to_context(*d, s->codecpar);
    (*d)->pkt_timebase = s->time_base;
    (*d)->thread_count = threads;
    return avcodec_open2(*d, c, NULL);
}

static int known(AVFormatContext *f) {
    if (!strstr(f->iformat->name, "mp4")) return 0;
    for (unsigned i = 0; i < f->nb_streams; i++) {
        AVCodecParameters *p = f->streams[i]->codecpar;
        if (p->codec_type == AVMEDIA_TYPE_VIDEO && (p->codec_id == AV_CODEC_ID_NONE || !p->width || !p->extradata_size)) return 0;
        if (p->codec_type == AVMEDIA_TYPE_AUDIO && (p->codec_id == AV_CODEC_ID_NONE || !p->sample_rate || !p->ch_layout.nb_channels || (p->codec_id == AV_CODEC_ID_AAC && !p->extradata_size))) return 0;
    }
    return 1;
}

// height: 0 keeps the picture size. Returns 0 at the end of the file, or a libav error.
int stream_run(const char *path, double start, int copy_video, int copy_audio, int height, int threads, const char *x264, int fd) {
    Out z = {0}, *o = &z;
    int r;
#ifdef _WIN32
    _setmode(fd, _O_BINARY); // or it turns every 0A in the video into 0D 0A
#endif
    av_log_set_level(getenv("PLAY_DEBUG") ? AV_LOG_VERBOSE : AV_LOG_FATAL);
    o->audio_next = -1;
    o->last[0] = o->last[1] = -1;
    o->frame = av_frame_alloc(); o->pic = av_frame_alloc(); o->snd = av_frame_alloc(); o->pkt = av_packet_alloc();
    AVPacket *p = av_packet_alloc();
    if ((r = avformat_open_input(&o->in, path, NULL, NULL)) < 0) goto end;
    // An MP4 says everything up front. Other files have to be read a little to find out.
    if (!known(o->in) && (r = avformat_find_stream_info(o->in, NULL)) < 0) goto end;
    if ((r = av_find_best_stream(o->in, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0)) < 0) goto end;
    o->iv = o->in->streams[r];
    if ((r = av_find_best_stream(o->in, AVMEDIA_TYPE_AUDIO, -1, o->iv->index, NULL, 0)) >= 0) o->ia = o->in->streams[r];
    for (unsigned i = 0; i < o->in->nb_streams; i++) if (o->in->streams[i] != o->iv && o->in->streams[i] != o->ia) o->in->streams[i]->discard = AVDISCARD_ALL;
    o->origin = o->in->start_time == AV_NOPTS_VALUE ? 0 : o->in->start_time;
    o->start = start * AV_TIME_BASE;

    if ((r = avformat_alloc_output_context2(&o->fmt, NULL, "mp4", NULL)) < 0) goto end;
    uint8_t *buf = av_malloc(1 << 16);
    o->fmt->pb = avio_alloc_context(buf, 1 << 16, 1, (void *)(intptr_t)fd, NULL, put, NULL);
    o->fmt->flags |= AVFMT_FLAG_CUSTOM_IO;
    o->fmt->avoid_negative_ts = AVFMT_AVOID_NEG_TS_DISABLED;
    o->ov = avformat_new_stream(o->fmt, NULL);
    if (copy_video) {
        if ((r = avcodec_parameters_copy(o->ov->codecpar, o->iv->codecpar)) < 0) goto end;
        o->ov->codecpar->codec_tag = o->iv->codecpar->codec_id == AV_CODEC_ID_HEVC ? MKTAG('h', 'v', 'c', '1') : 0;
        o->ov->time_base = o->iv->time_base;
    } else {
        if ((r = open_decoder(o->iv, &o->vd, threads)) < 0) goto end;
        const AVCodec *c = avcodec_find_encoder_by_name("libx264");
        if (!c) { r = AVERROR_ENCODER_NOT_FOUND; goto end; }
        AVCodecContext *e = o->ve = avcodec_alloc_context3(c);
        int w = o->iv->codecpar->width, h = o->iv->codecpar->height;
        if (height && h > height) { w = av_rescale(w, height, h); h = height; }
        e->width = w & ~1; e->height = h & ~1; e->pix_fmt = AV_PIX_FMT_YUV420P;
        e->time_base = AV_TIME_BASE_Q;
        e->framerate = av_guess_frame_rate(o->in, o->iv, NULL);
        if (e->framerate.num <= 0 || e->framerate.den <= 0) e->framerate = (AVRational){25, 1};
        e->sample_aspect_ratio = o->iv->codecpar->sample_aspect_ratio;
        e->color_range = AVCOL_RANGE_MPEG; e->colorspace = o->iv->codecpar->color_space;
        e->gop_size = 2 * FFMAX(1, (int)(av_q2d(e->framerate) + .5));
        e->thread_count = threads;
        e->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
        av_opt_set(e->priv_data, "preset", "veryfast", 0);
        av_opt_set(e->priv_data, "crf", "23", 0);
        if (x264 && *x264) av_opt_set(e->priv_data, "x264-params", x264, 0);
        if ((r = avcodec_open2(e, c, NULL)) < 0 || (r = avcodec_parameters_from_context(o->ov->codecpar, e)) < 0) goto end;
        o->ov->time_base = (AVRational){1, 90000};
    }
    if (o->ia && copy_audio) {
        o->oa = avformat_new_stream(o->fmt, NULL);
        if ((r = avcodec_parameters_copy(o->oa->codecpar, o->ia->codecpar)) < 0) goto end;
        o->oa->codecpar->codec_tag = 0;
        o->oa->time_base = o->ia->time_base;
    } else if (o->ia && open_decoder(o->ia, &o->ad, 1) >= 0) { // better silent than not at all
        const AVCodec *c = avcodec_find_encoder(AV_CODEC_ID_AAC);
        AVCodecContext *e = o->ae = avcodec_alloc_context3(c);
        e->sample_fmt = AV_SAMPLE_FMT_FLTP; e->sample_rate = o->ia->codecpar->sample_rate >= 44100 && o->ia->codecpar->sample_rate <= 48000 ? o->ia->codecpar->sample_rate : 48000;
        av_channel_layout_default(&e->ch_layout, 2);
        e->bit_rate = 160000; e->time_base = (AVRational){1, e->sample_rate}; e->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
        if ((r = avcodec_open2(e, c, NULL)) < 0) goto end;
        o->oa = avformat_new_stream(o->fmt, NULL);
        if ((r = avcodec_parameters_from_context(o->oa->codecpar, e)) < 0) goto end;
        o->oa->time_base = e->time_base;
        if (!(o->fifo = av_audio_fifo_alloc(e->sample_fmt, 2, 8192))) { r = AVERROR(ENOMEM); goto end; }
    }
    AVDictionary *opt = NULL;
    av_dict_set(&opt, "movflags", "empty_moov+default_base_moof+frag_custom+frag_discont+negative_cts_offsets", 0);
    r = avformat_write_header(o->fmt, &opt);
    av_dict_free(&opt);
    if (r < 0) goto end;
    avio_flush(o->fmt->pb);

    if (o->start > 0 && (r = avformat_seek_file(o->in, -1, INT64_MIN, o->start + o->origin, o->start + o->origin, 0)) < 0) goto end;
    int begun = 0;
    o->piece = start;
    while ((r = av_read_frame(o->in, p)) >= 0) {
        int video = p->stream_index == o->iv->index;
        if (!video && (!o->ia || p->stream_index != o->ia->index)) { av_packet_unref(p); continue; }
        AVStream *s = video ? o->iv : o->ia;
        int64_t ts = p->pts != AV_NOPTS_VALUE ? p->pts : p->dts;
        if (video ? copy_video : copy_audio) {
            // A copied picture can only start at a keyframe, which then sets the start for all.
            if (video && !begun) {
                if (!(p->flags & AV_PKT_FLAG_KEY) || ts == AV_NOPTS_VALUE) { av_packet_unref(p); continue; }
                begun = 1; o->start = micros(o, ts, s); o->piece = o->done = o->start / 1e6;
            }
            if (!video && ((copy_video && !begun) || ts == AV_NOPTS_VALUE || micros(o, ts, s) < o->start)) { av_packet_unref(p); continue; }
            int64_t shift = av_rescale_q(o->origin, AV_TIME_BASE_Q, s->time_base);
            if (p->pts != AV_NOPTS_VALUE) p->pts -= shift;
            if (p->dts != AV_NOPTS_VALUE) p->dts -= shift;
            r = write_packet(o, p, s->time_base, video ? o->ov : o->oa);
        } else if (video || (o->ad && (!copy_video || begun))) r = decode(o, p, video);
        av_packet_unref(p);
        if (r < 0) goto end;
    }
    if (r == AVERROR_EOF) r = 0;
    if (o->vd && (decode(o, NULL, 1) < 0 || encode(o, o->ve, NULL, o->ov) < 0)) r = AVERROR_EXTERNAL;
    if (o->ad) { decode(o, NULL, 0); if (o->audio_next >= 0) audio_out(o, 1); encode(o, o->ae, NULL, o->oa); }
    av_write_frame(o->fmt, NULL);
    av_write_trailer(o->fmt);
    avio_flush(o->fmt->pb);
end: // the process ends here too, which frees the rest
    return r;
}
