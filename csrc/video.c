// A small reader over libav: open a file once, then jump around in it and take scaled pictures.
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/display.h>
#include <libavutil/imgutils.h>
#include <libswscale/swscale.h>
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
} Video;

void video_close(Video *v) {
    if (!v) return;
    sws_free_context(&v->sws[0]);
    sws_free_context(&v->sws[1]);
    av_frame_free(&v->frame);
    av_packet_free(&v->pkt);
    avcodec_free_context(&v->dec);
    avformat_close_input(&v->fmt);
    av_free(v);
}

// Returns 0, or a libav error. *rotated is set if players would turn the picture.
int video_open(const char *path, Video **out, int *width, int *height, int *rotated) {
    av_log_set_level(AV_LOG_FATAL);
    Video *v = av_mallocz(sizeof *v);
    const AVCodec *codec = NULL;
    int r;
    if (!v) return AVERROR(ENOMEM);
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
    v->dec->thread_count = 1; // the caller runs one reader per core instead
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

// Decodes the next picture at or after v->want into v->frame.
int video_next(Video *v, int keyframes_only) {
    for (;;) {
        int r = avcodec_receive_frame(v->dec, v->frame);
        if (r >= 0) {
            int64_t t = v->frame->best_effort_timestamp;
            if (!keyframes_only && t != AV_NOPTS_VALUE && t < v->want) continue;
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
        int key = v->pkt->flags & AV_PKT_FLAG_KEY;
        r = avcodec_send_packet(v->dec, v->pkt);
        av_packet_unref(v->pkt);
        // Decoders hold pictures back until they've seen more video, in case the order changes. We
        // only want this one, so ask for it now instead of reading on to the next keyframe.
        if (keyframes_only && key && r >= 0) {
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
