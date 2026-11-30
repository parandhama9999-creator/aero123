package com.aistudio.aerofast.rust;

import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.MediaMuxer;

import java.io.IOException;
import java.nio.ByteBuffer;

/**
 * H.264 MP4 through the phone's encoder. Rust draws each frame and converts it to Y, U and V planes (BT.601);
 * this class copies the planes into the encoder's input image (whatever its strides) and muxes the output.
 */
public class Mp4Writer {
    private final MediaCodec codec;
    private final MediaMuxer muxer;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
    private final int width, height;
    private int track = -1;
    private boolean muxing;

    Mp4Writer(String path, int width, int height, int fps, int bitRate) throws IOException {
        this.width = width;
        this.height = height;
        MediaFormat f = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height);
        f.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        f.setInteger(MediaFormat.KEY_BIT_RATE, bitRate);
        f.setInteger(MediaFormat.KEY_FRAME_RATE, fps);
        f.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
        codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
        codec.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
        codec.start();
        muxer = new MediaMuxer(path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
    }

    /** One frame: y is width × height, u and v are (width/2) × (height/2). */
    public void frame(byte[] y, byte[] u, byte[] v, long ptsUs) {
        int idx;
        while ((idx = codec.dequeueInputBuffer(10_000)) < 0) drain(false);
        Image img = codec.getInputImage(idx);
        if (img == null) throw new IllegalStateException("encoder gave no input image");
        copyPlane(img.getPlanes()[0], y, width, height);
        copyPlane(img.getPlanes()[1], u, width / 2, height / 2);
        copyPlane(img.getPlanes()[2], v, width / 2, height / 2);
        codec.queueInputBuffer(idx, 0, width * height * 3 / 2, ptsUs, 0);
        drain(false);
    }

    private static void copyPlane(Image.Plane p, byte[] src, int w, int h) {
        ByteBuffer b = p.getBuffer();
        int rs = p.getRowStride(), ps = p.getPixelStride();
        for (int row = 0; row < h; row++) {
            int base = row * rs;
            if (ps == 1) {
                b.position(base);
                b.put(src, row * w, w);
            } else {
                for (int col = 0; col < w; col++) b.put(base + col * ps, src[row * w + col]);
            }
        }
    }

    private void drain(boolean endOfStream) {
        while (true) {
            int idx = codec.dequeueOutputBuffer(info, 10_000);
            if (idx == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!endOfStream) return;
            } else if (idx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                track = muxer.addTrack(codec.getOutputFormat());
                muxer.start();
                muxing = true;
            } else if (idx >= 0) {
                ByteBuffer buf = codec.getOutputBuffer(idx);
                if (buf != null && info.size > 0 && muxing && (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) {
                    buf.position(info.offset);
                    buf.limit(info.offset + info.size);
                    muxer.writeSampleData(track, buf, info);
                }
                codec.releaseOutputBuffer(idx, false);
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) return;
            }
        }
    }

    /** Ends the stream at ptsUs and closes the file. */
    public void finish(long ptsUs) {
        try {
            int idx;
            while ((idx = codec.dequeueInputBuffer(10_000)) < 0) drain(false);
            codec.queueInputBuffer(idx, 0, 0, ptsUs, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
            drain(true);
        } finally {
            release();
        }
    }

    public void release() {
        try {
            codec.stop();
        } catch (Exception ignored) {
        }
        codec.release();
        if (muxing) {
            try {
                muxer.stop();
            } catch (Exception ignored) {
            }
        }
        muxer.release();
    }
}
