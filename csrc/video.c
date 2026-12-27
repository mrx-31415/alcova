// A small reader over libav: open a file once, then jump around in it and take scaled pictures.
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/avstring.h>
#include <libavutil/display.h>
#include <libavutil/imgutils.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <libavutil/time.h>
#include <libswscale/swscale.h>
#include <math.h>
#include <string.h>

typedef struct Video {
    AVFormatContext *fmt;
    AVCodecContext *dec;
    AVStream *st;
    AVPacket *pkt;
    AVFrame *frame;
    SwsContext *sws[2];
    int draining;
    int64_t want; // frames before this timestamp are not needed
    int64_t alone; // a keyframe with this timestamp is all that is needed
    int64_t first; // the timestamp of the first packet since this was cleared, if that is a keyframe
    int64_t until; // when set, the time after which any frame will do
    AVFrame *upright;
    int quarters; // how often to turn the picture clockwise by 90 degrees
} Video;

void video_close(Video *v) {
    if (!v) return;
    sws_free_context(&v->sws[0]);
    sws_free_context(&v->sws[1]);
    av_frame_free(&v->frame);
    av_frame_free(&v->upright);
    av_packet_free(&v->pkt);
    avcodec_free_context(&v->dec);
    avformat_close_input(&v->fmt);
    av_free(v);
}

// Returns 0, or a libav error. *rotated is set if players would turn the picture.
int video_open(const char *path, Video **out, int *width, int *height, int *rotated, int threads) {
    av_log_set_level(AV_LOG_FATAL);
    Video *v = av_mallocz(sizeof *v);
    const AVCodec *codec = NULL;
    int r;
    if (!v) return AVERROR(ENOMEM);
    v->alone = AV_NOPTS_VALUE;
    if ((r = avformat_open_input(&v->fmt, path, NULL, NULL)) < 0) goto fail;
    if ((r = avformat_find_stream_info(v->fmt, NULL)) < 0) goto fail;
    if ((r = av_find_best_stream(v->fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0)) < 0) goto fail;
    v->st = v->fmt->streams[r];
    for (unsigned i = 0; i < v->fmt->nb_streams; i++)
        if (v->fmt->streams[i] != v->st) v->fmt->streams[i]->discard = AVDISCARD_ALL;
    r = AVERROR(ENOMEM);
    if (!(v->dec = avcodec_alloc_context3(codec)) || !(v->pkt = av_packet_alloc()) || !(v->frame = av_frame_alloc())) goto fail;
    if ((r = avcodec_parameters_to_context(v->dec, v->st->codecpar)) < 0) goto fail;
    v->dec->pkt_timebase = v->st->time_base;
    v->dec->thread_count = threads; // 1 where the caller runs one reader per core instead
    if ((r = avcodec_open2(v->dec, codec, NULL)) < 0) goto fail;
    const AVPacketSideData *m = av_packet_side_data_get(v->st->codecpar->coded_side_data, v->st->codecpar->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    *rotated = m && av_display_rotation_get((const int32_t *)m->data) != 0;
    *width = v->dec->width;
    *height = v->dec->height;
    *out = v;
    return 0;
fail:
    video_close(v);
    return r;
}

// Some cameras store the picture lying down and note how to turn it. From here on it is given upright, as ffmpeg does.
int video_turn(Video *v, int *width, int *height) {
    const AVPacketSideData *m = av_packet_side_data_get(v->st->codecpar->coded_side_data, v->st->codecpar->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    double by = m ? -av_display_rotation_get((const int32_t *)m->data) : 0;
    if (isnan(by)) by = 0;
    v->quarters = (int)lround(by / 90) & 3;
    if (v->quarters && !(v->upright = av_frame_alloc())) return AVERROR(ENOMEM);
    *width = v->quarters & 1 ? v->dec->height : v->dec->width;
    *height = v->quarters & 1 ? v->dec->width : v->dec->height;
    return 0;
}

static int turn(Video *v) {
    AVFrame *f = v->frame, *u = v->upright;
    const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(f->format);
    int odd = v->quarters & 1, r;
    if (!d || d->flags & (AV_PIX_FMT_FLAG_HWACCEL | AV_PIX_FMT_FLAG_BITSTREAM | AV_PIX_FMT_FLAG_PAL) || (odd && d->log2_chroma_w != d->log2_chroma_h)) return AVERROR(ENOSYS);
    av_frame_unref(u);
    u->format = f->format; u->width = odd ? f->height : f->width; u->height = odd ? f->width : f->height;
    if ((r = av_frame_get_buffer(u, 0)) < 0 || (r = av_frame_copy_props(u, f)) < 0) return r;
    for (int p = 0; p < av_pix_fmt_count_planes(f->format); p++) {
        int step = 1, chroma = p == 1 || p == 2;
        for (int c = 0; c < d->nb_components; c++) if (d->comp[c].plane == p) step = d->comp[c].step;
        int w = chroma ? AV_CEIL_RSHIFT(u->width, d->log2_chroma_w) : u->width, h = chroma ? AV_CEIL_RSHIFT(u->height, d->log2_chroma_h) : u->height;
        for (int y = 0; y < h; y++)
            for (int x = 0; x < w; x++) {
                int sx = v->quarters == 1 ? y : v->quarters == 2 ? w - 1 - x : h - 1 - y, sy = v->quarters == 1 ? w - 1 - x : v->quarters == 2 ? h - 1 - y : x;
                memcpy(u->data[p] + y * (ptrdiff_t)u->linesize[p] + x * step, f->data[p] + sy * (ptrdiff_t)f->linesize[p] + sx * step, step);
            }
    }
    return 0;
}

// Decodes the next picture at or after v->want into v->frame.
int video_next(Video *v, int keyframes_only) {
    for (;;) {
        int r = avcodec_receive_frame(v->dec, v->frame);
        if (r >= 0) {
            int64_t t = v->frame->best_effort_timestamp;
            if (!keyframes_only && t != AV_NOPTS_VALUE && t < v->want && !(v->until && av_gettime_relative() >= v->until)) continue;
            return 0;
        }
        if (r != AVERROR(EAGAIN)) return r;
        if (v->draining) return AVERROR_EOF;
        while ((r = av_read_frame(v->fmt, v->pkt)) >= 0 && v->pkt->stream_index != v->st->index) av_packet_unref(v->pkt);
        if (r == AVERROR_EOF) {
            v->draining = 1;
            avcodec_send_packet(v->dec, NULL);
            continue;
        }
        if (r < 0) return r;
        // A picture nothing else refers to can be skipped without changing any later picture.
        v->dec->skip_frame = keyframes_only ? AVDISCARD_NONKEY
            : v->pkt->pts != AV_NOPTS_VALUE && v->pkt->pts < v->want ? AVDISCARD_NONREF : AVDISCARD_DEFAULT;
        int key = v->pkt->flags & AV_PKT_FLAG_KEY, alone = v->alone != AV_NOPTS_VALUE && v->pkt->pts == v->alone;
        if (v->first == AV_NOPTS_VALUE) v->first = key ? v->pkt->pts : INT64_MAX;
        r = avcodec_send_packet(v->dec, v->pkt);
        av_packet_unref(v->pkt);
        // Decoders hold pictures back until they've seen more video, in case the order changes. We
        // only want this one, so ask for it now instead of reading on to the next keyframe.
        if ((keyframes_only || alone) && key && r >= 0) {
            v->draining = 1;
            avcodec_send_packet(v->dec, NULL);
        }
        if (r < 0 && r != AVERROR_INVALIDDATA) return r; // like ffmpeg, step over damaged packets
    }
}

// Moves to `us` and decodes the picture there: the same one `ffmpeg -ss` picks, or with
// keyframes_only just the keyframe before it.
int video_at(Video *v, int64_t us, int keyframes_only) {
    if (v->fmt->start_time != AV_NOPTS_VALUE) us += v->fmt->start_time;
    int64_t seek = us;
    if (!(v->fmt->iformat->flags & AVFMT_SEEK_TO_PTS) && v->st->codecpar->video_delay) seek -= 3 * AV_TIME_BASE / 23;
    int r = avformat_seek_file(v->fmt, -1, INT64_MIN, seek, seek, 0);
    if (r < 0) return r;
    avcodec_flush_buffers(v->dec);
    v->draining = 0;
    v->want = av_rescale_q(us, AV_TIME_BASE_Q, v->st->time_base);
    return video_next(v, keyframes_only);
}

// The picture with exactly this timestamp in this stream, or an error: never one beside it.
int video_exactly(Video *v, int stream, int64_t num, int64_t den, int64_t pts) {
    if (stream != v->st->index || num != v->st->time_base.num || den != v->st->time_base.den) return AVERROR_STREAM_NOT_FOUND;
    // From the last keyframe before it, or only that one if it is the one. A picture that shows before the keyframe it is
    // stored after can need what comes earlier, so that one doesn't count.
    if (avformat_seek_file(v->fmt, v->st->index, INT64_MIN, pts, pts, 0) >= 0) {
        avcodec_flush_buffers(v->dec);
        v->draining = 0;
        v->want = v->alone = pts;
        v->first = AV_NOPTS_VALUE;
        v->until = 0;
        int r = video_next(v, 0);
        v->alone = AV_NOPTS_VALUE;
        if (r >= 0 && v->first != AV_NOPTS_VALUE && v->first <= pts && v->frame->best_effort_timestamp == pts) return 0;
    }
    // Times in an index can be a little off, and a few files start decoding later than asked.
    for (int back = 0; back < 2; back++) {
        int64_t from = pts - av_rescale_q(back ? 10 * AV_TIME_BASE : 3 * AV_TIME_BASE / 23, AV_TIME_BASE_Q, v->st->time_base);
        int r = avformat_seek_file(v->fmt, v->st->index, INT64_MIN, from, from, 0);
        if (r < 0) r = avformat_seek_file(v->fmt, v->st->index, INT64_MIN, from, pts, 0);
        if (r < 0) continue;
        avcodec_flush_buffers(v->dec);
        v->draining = 0;
        v->want = pts;
        v->until = 0;
        if (video_next(v, 0) >= 0 && v->frame->best_effort_timestamp == pts) return 0;
    }
    return AVERROR_INVALIDDATA;
}

// The same picture as video_at, but reads on from where it is when that is the shorter way. With `within` it
// gives up after that many microseconds, and the last picture it came to stays: the next call goes on from there.
int video_toward(Video *v, int64_t us, int64_t within) {
    int64_t file = v->fmt->start_time == AV_NOPTS_VALUE ? us : us + v->fmt->start_time;
    int64_t want = av_rescale_q(file, AV_TIME_BASE_Q, v->st->time_base), at = v->frame->data[0] ? v->frame->best_effort_timestamp : AV_NOPTS_VALUE;
    // It is there already: the first picture that isn't before `want`.
    if (at != AV_NOPTS_VALUE && v->want <= want && want <= at) return 0;
    int ahead = !v->draining && at != AV_NOPTS_VALUE && at < want;
    if (ahead) {
        // A keyframe in between is a better place to start from.
        const AVIndexEntry *key = avformat_index_get_entry_from_timestamp(v->st, want, AVSEEK_FLAG_BACKWARD);
        ahead = key ? key->timestamp <= at : av_rescale_q(want - at, v->st->time_base, AV_TIME_BASE_Q) < 2 * AV_TIME_BASE;
    }
    v->until = within ? av_gettime_relative() + within : 0;
    int r;
    if (ahead) {
        v->want = want;
        r = video_next(v, 0);
    } else r = video_at(v, us, 0);
    v->until = 0;
    return r;
}

// Reads on to `us` without jumping, for files that can't. Past the end the last picture stays.
int video_on(Video *v, int64_t us) {
    if (v->fmt->start_time != AV_NOPTS_VALUE) us += v->fmt->start_time;
    v->want = av_rescale_q(us, AV_TIME_BASE_Q, v->st->time_base);
    if (v->frame->data[0] && v->frame->best_effort_timestamp >= v->want) return 0;
    for (;;) {
        // The decoder empties the frame before it knows whether there is another one.
        AVFrame *last = av_frame_clone(v->frame);
        int64_t want = v->want;
        v->want = INT64_MIN;
        int r = video_next(v, 0);
        v->want = want;
        if (r == AVERROR_EOF && last && last->data[0]) { av_frame_free(&v->frame); v->frame = last; return 0; }
        av_frame_free(&last);
        if (r < 0 || v->frame->best_effort_timestamp == AV_NOPTS_VALUE || v->frame->best_effort_timestamp >= v->want) return r;
    }
}

// Seconds from the start of the file.
double video_time(Video *v) {
    double t = v->frame->best_effort_timestamp * av_q2d(v->st->time_base);
    return v->fmt->start_time == AV_NOPTS_VALUE ? t : t - v->fmt->start_time / (double)AV_TIME_BASE;
}

double video_fps(Video *v) { return av_q2d(av_guess_frame_rate(v->fmt, v->st, NULL)); }
int video_colorspace(Video *v) { return v->frame->colorspace; }

// Scales the current picture. yuv: planar 4:2:0 in video range, else packed BGR.
// The BGR settings reproduce `ffmpeg -vf scale=W:H -c:v bmp` exactly; phashes depend on that.
int video_scale(Video *v, int yuv, int width, int height, uint8_t *out) {
    AVFrame *f = v->frame;
    if (f->width != v->dec->width || f->height != v->dec->height) return AVERROR_INPUT_CHANGED;
    if (v->quarters) {
        int t = turn(v);
        if (t < 0) return t;
        f = v->upright;
    }
    enum AVPixelFormat to = yuv ? AV_PIX_FMT_YUV420P : AV_PIX_FMT_BGR24;
    SwsContext *s = v->sws[yuv];
    if (s && (s->src_w != f->width || s->src_h != f->height || s->src_format != f->format)) return AVERROR_INPUT_CHANGED;
    if (s && (s->dst_w != width || s->dst_h != height)) {
        sws_free_context(&v->sws[yuv]);
        s = NULL;
    }
    if (!s) {
        if (!(s = v->sws[yuv] = sws_alloc_context())) return AVERROR(ENOMEM);
        s->flags = SWS_BICUBIC;
        s->src_w = f->width; s->src_h = f->height; s->src_format = f->format;
        s->dst_w = width; s->dst_h = height; s->dst_format = to;
        int r = sws_init_context(s, NULL, NULL);
        if (r < 0) return r;
        const int *from = sws_getCoefficients(f->colorspace == AVCOL_SPC_UNSPECIFIED ? SWS_CS_DEFAULT : f->colorspace);
        sws_setColorspaceDetails(s, from, f->color_range == AVCOL_RANGE_JPEG, yuv ? from : sws_getCoefficients(SWS_CS_DEFAULT), !yuv, 0, 1 << 16, 1 << 16);
    }
    // Into an aligned buffer first: the scaler may write a little past the end of a row.
    uint8_t *data[4];
    int lines[4];
    int r = av_image_alloc(data, lines, width, height, to, 64);
    if (r < 0) return r;
    r = sws_scale(s, (const uint8_t *const *)f->data, f->linesize, 0, f->height, data, lines);
    if (r >= 0) r = av_image_copy_to_buffer(out, av_image_get_buffer_size(to, width, height, 1), (const uint8_t *const *)data, lines, to, width, height, 1);
    av_freep(&data[0]);
    return r < 0 ? r : 0;
}

void video_error(int code, char *buf, size_t n) { av_strerror(code, buf, n); }

typedef struct About { double duration, fps; int64_t bit_rate; int width, height; char container[64], video[32], audio[32]; } About;

// What is in a file, without decoding any of it.
int video_about(const char *path, About *a) {
    AVFormatContext *fmt = NULL;
    av_log_set_level(AV_LOG_FATAL);
    memset(a, 0, sizeof *a);
    int r = avformat_open_input(&fmt, path, NULL, NULL);
    if (r < 0) return r;
    if ((r = avformat_find_stream_info(fmt, NULL)) < 0) goto done;
    int vi = av_find_best_stream(fmt, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0), ai = av_find_best_stream(fmt, AVMEDIA_TYPE_AUDIO, -1, vi, NULL, 0);
    // A song with a picture of its album isn't a video.
    if (vi < 0 || fmt->streams[vi]->disposition & AV_DISPOSITION_ATTACHED_PIC) { r = AVERROR_STREAM_NOT_FOUND; goto done; }
    AVStream *st = fmt->streams[vi];
    const AVPacketSideData *m = av_packet_side_data_get(st->codecpar->coded_side_data, st->codecpar->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    double by = m ? av_display_rotation_get((const int32_t *)m->data) : 0;
    int odd = !isnan(by) && (int)lround(by / 90) & 1;
    a->width = odd ? st->codecpar->height : st->codecpar->width;
    a->height = odd ? st->codecpar->width : st->codecpar->height;
    a->duration = fmt->duration == AV_NOPTS_VALUE ? 0 : fmt->duration / (double)AV_TIME_BASE;
    a->fps = st->avg_frame_rate.den ? av_q2d(st->avg_frame_rate) : 0;
    a->bit_rate = fmt->bit_rate;
    av_strlcpy(a->container, fmt->iformat->name, sizeof a->container);
    av_strlcpy(a->video, avcodec_get_name(st->codecpar->codec_id), sizeof a->video);
    if (ai >= 0) av_strlcpy(a->audio, avcodec_get_name(fmt->streams[ai]->codecpar->codec_id), sizeof a->audio);
    r = 0;
done:
    avformat_close_input(&fmt);
    return r;
}

// Writes a small silent MP4 from planar 4:2:0 pictures.
typedef struct Clip { AVFormatContext *fmt; AVCodecContext *enc; AVStream *st; AVFrame *f; AVPacket *p; int64_t n; } Clip;

void clip_close(Clip *c) {
    if (!c) return;
    if (c->fmt) avio_closep(&c->fmt->pb);
    avformat_free_context(c->fmt);
    avcodec_free_context(&c->enc);
    av_frame_free(&c->f);
    av_packet_free(&c->p);
    av_free(c);
}
int clip_open(const char *path, int width, int height, double fps, int colorspace, Clip **out) {
    Clip *c = av_mallocz(sizeof *c);
    const AVCodec *x264 = avcodec_find_encoder_by_name("libx264");
    AVDictionary *o = NULL;
    int r = AVERROR(ENOMEM);
    if (!c) return r;
    if (!x264) { r = AVERROR_ENCODER_NOT_FOUND; goto fail; }
    if (avformat_alloc_output_context2(&c->fmt, NULL, "mp4", path) < 0 || !(c->st = avformat_new_stream(c->fmt, NULL)) || !(c->enc = avcodec_alloc_context3(x264)) || !(c->f = av_frame_alloc()) || !(c->p = av_packet_alloc())) goto fail;
    AVRational rate = av_d2q(fps, 100000);
    c->enc->width = c->f->width = width; c->enc->height = c->f->height = height;
    c->enc->pix_fmt = c->f->format = AV_PIX_FMT_YUV420P;
    c->enc->framerate = rate; c->enc->time_base = av_inv_q(rate);
    c->enc->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
    if (colorspace == AVCOL_SPC_BT709) { c->enc->colorspace = AVCOL_SPC_BT709; c->enc->color_primaries = AVCOL_PRI_BT709; c->enc->color_trc = AVCOL_TRC_BT709; }
    av_dict_set(&o, "preset", "fast", 0);
    // Seen small and for a few seconds. At 21 a clip is half as large again, and measures almost the same (SSIM 0.955 and 0.951).
    av_dict_set(&o, "crf", "24", 0);
    // At the same SSIM, 8% smaller than without, for a fifth more time. Slower presets give no more than that.
    c->enc->max_b_frames = 5; c->enc->refs = 5;
    av_dict_set(&o, "b_strategy", "2", 0);
    r = avcodec_open2(c->enc, x264, &o);
    av_dict_free(&o);
    if (r < 0 || (r = avcodec_parameters_from_context(c->st->codecpar, c->enc)) < 0 || (r = av_frame_get_buffer(c->f, 0)) < 0) goto fail;
    c->st->time_base = c->enc->time_base;
    c->st->avg_frame_rate = rate;
    if ((r = avio_open(&c->fmt->pb, path, AVIO_FLAG_WRITE)) < 0) goto fail;
    av_dict_set(&o, "movflags", "+faststart", 0);
    r = avformat_write_header(c->fmt, &o);
    av_dict_free(&o);
    if (r < 0) goto fail;
    *out = c;
    return 0;
fail:
    clip_close(c);
    return r;
}
static int clip_send(Clip *c, AVFrame *f) {
    int r = avcodec_send_frame(c->enc, f);
    while (r >= 0 && (r = avcodec_receive_packet(c->enc, c->p)) >= 0) {
        c->p->duration = 1;
        av_packet_rescale_ts(c->p, c->enc->time_base, c->st->time_base);
        c->p->stream_index = 0;
        r = av_interleaved_write_frame(c->fmt, c->p);
    }
    return r == AVERROR(EAGAIN) || r == AVERROR_EOF ? 0 : r;
}
int clip_put(Clip *c, const uint8_t *yuv) {
    uint8_t *from[4];
    int lines[4], r;
    if ((r = av_frame_make_writable(c->f)) < 0 || (r = av_image_fill_arrays(from, lines, yuv, AV_PIX_FMT_YUV420P, c->f->width, c->f->height, 1)) < 0) return r;
    av_image_copy(c->f->data, c->f->linesize, (const uint8_t **)from, lines, AV_PIX_FMT_YUV420P, c->f->width, c->f->height);
    c->f->pts = c->n++;
    return clip_send(c, c->f);
}
int clip_finish(Clip *c) {
    int r = clip_send(c, NULL);
    return r < 0 ? r : av_write_trailer(c->fmt);
}

// What is in a clip a plugin made. The rules about what is allowed are the caller's.
typedef struct ClipAbout {
    char container[16], codec[16];
    int streams, profile, level, depth, is420, width, height, frames, written;
    double duration, fps;
    unsigned char avcc[3]; // profile, compatibility and level from H.264's avcC, for the codec string browsers want
} ClipAbout;

// Reads a clip, decodes every frame of its video, and, if it is MP4 or WebM, writes the video alone again to `out`,
// without re-encoding and without metadata. Stops counting past `most_frames`. Returns 0, or a libav error.
int clip_check(const char *in, const char *out, int most_frames, ClipAbout *a) {
    AVFormatContext *fmt = NULL, *o = NULL;
    AVCodecContext *dec = NULL;
    AVPacket *pkt = NULL;
    AVFrame *frame = NULL;
    AVDictionary *opts = NULL;
    const AVCodec *codec = NULL;
    int r, vi;
    av_log_set_level(AV_LOG_FATAL);
    memset(a, 0, sizeof *a);
    if ((r = avformat_open_input(&fmt, in, NULL, NULL)) < 0) return r;
    if ((r = avformat_find_stream_info(fmt, NULL)) < 0) goto done;
    a->streams = fmt->nb_streams;
    const char *name = fmt->iformat->name;
    const char *kind = strstr(name, "mp4") ? "mp4" : strstr(name, "webm") ? "webm" : "";
    av_strlcpy(a->container, kind, sizeof a->container);
    if ((vi = r = av_find_best_stream(fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0)) < 0) goto done;
    AVStream *st = fmt->streams[vi];
    AVCodecParameters *p = st->codecpar;
    const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(p->format);
    av_strlcpy(a->codec, avcodec_get_name(p->codec_id), sizeof a->codec);
    a->profile = p->profile; a->level = p->level; a->width = p->width; a->height = p->height;
    a->depth = d ? d->comp[0].depth : 0;
    a->is420 = d && d->nb_components == 3 && d->log2_chroma_w == 1 && d->log2_chroma_h == 1 && !(d->flags & AV_PIX_FMT_FLAG_RGB);
    a->duration = fmt->duration == AV_NOPTS_VALUE ? 0 : fmt->duration / (double)AV_TIME_BASE;
    a->fps = st->avg_frame_rate.den ? av_q2d(st->avg_frame_rate) : 0;
    if (p->codec_id == AV_CODEC_ID_H264 && p->extradata_size >= 4 && p->extradata[0] == 1) memcpy(a->avcc, p->extradata + 1, 3);
    r = AVERROR(ENOMEM);
    if (!(dec = avcodec_alloc_context3(codec)) || !(pkt = av_packet_alloc()) || !(frame = av_frame_alloc())) goto done;
    if ((r = avcodec_parameters_to_context(dec, p)) < 0) goto done;
    dec->thread_count = 1;
    if ((r = avcodec_open2(dec, codec, NULL)) < 0) goto done;
    AVStream *os = NULL;
    if (*kind) {
        if ((r = avformat_alloc_output_context2(&o, NULL, kind, out)) < 0) goto done;
        r = AVERROR(ENOMEM);
        if (!(os = avformat_new_stream(o, NULL))) goto done;
        if ((r = avcodec_parameters_copy(os->codecpar, p)) < 0) goto done;
        os->codecpar->codec_tag = p->codec_id == AV_CODEC_ID_HEVC && !strcmp(kind, "mp4") ? MKTAG('h', 'v', 'c', '1') : 0;
        os->time_base = st->time_base;
        if ((r = avio_open(&o->pb, out, AVIO_FLAG_WRITE)) < 0) goto done;
        if (!strcmp(kind, "mp4")) av_dict_set(&opts, "movflags", "+faststart", 0);
        if ((r = avformat_write_header(o, &opts)) < 0) goto done;
    }
    for (int end = 0; !end && a->frames <= most_frames;) {
        if ((r = av_read_frame(fmt, pkt)) == AVERROR_EOF) { end = 1; r = avcodec_send_packet(dec, NULL); }
        else if (r < 0) goto done;
        else if (pkt->stream_index != vi) { av_packet_unref(pkt); continue; }
        else r = avcodec_send_packet(dec, pkt);
        if (r < 0) goto done;
        while ((r = avcodec_receive_frame(dec, frame)) >= 0) { a->frames++; av_frame_unref(frame); }
        if (r != AVERROR(EAGAIN) && r != AVERROR_EOF) goto done;
        if (!end && o) {
            av_packet_rescale_ts(pkt, st->time_base, os->time_base);
            pkt->stream_index = 0;
            pkt->pos = -1;
            if ((r = av_interleaved_write_frame(o, pkt)) < 0) goto done;
        } else if (!end) av_packet_unref(pkt);
    }
    r = 0;
    if (o && a->frames <= most_frames) { if ((r = av_write_trailer(o)) < 0) goto done; a->written = 1; }
done:
    av_dict_free(&opts);
    if (o) { avio_closep(&o->pb); avformat_free_context(o); }
    av_frame_free(&frame);
    av_packet_free(&pkt);
    avcodec_free_context(&dec);
    avformat_close_input(&fmt);
    return r;
}
