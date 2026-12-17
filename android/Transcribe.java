package local.filter;

import static local.filter.Core.*;
import android.content.*;
import android.media.*;
import android.net.Uri;
import android.os.*;
import android.speech.*;
import java.io.*;
import java.nio.*;
import java.util.ArrayList;

// Voice message transcription with the phone's own on-device speech recognizer. Audio never leaves the phone.
final class Transcribe {
  static void run(Context c, Uri audio, String key) throws Exception {
    if (Build.VERSION.SDK_INT < 33 || !SpeechRecognizer.isOnDeviceRecognitionAvailable(c))
      throw new Exception("This phone has no on-device speech recognition (Android 13+ with a speech service such as Speech Services by Google)");
    p.edit().putString("transcript:" + key, "Transcribing…").apply();
    refresh(c);
    io.execute(() -> {
      try {
        int[] format = new int[2];
        File pcm = decode(c, audio, format);
        new Handler(Looper.getMainLooper()).post(() -> listen(c, pcm, format, key));
      } catch (Exception e) {
        done(c, key, "Could not read this audio: " + e.getMessage());
      }
    });
  }

  static void done(Context c, String key, String text) {
    p.edit().putString("transcript:" + key, text).apply();
    refresh(c);
  }

  // Decodes any audio Android can play into 16-bit mono PCM.
  static File decode(Context c, Uri audio, int[] format) throws Exception {
    MediaExtractor ex = new MediaExtractor();
    ex.setDataSource(c, audio, null);
    int track = -1;
    MediaFormat in = null;
    for (int i = 0; i < ex.getTrackCount(); i++) {
      MediaFormat f = ex.getTrackFormat(i);
      String mime = f.getString(MediaFormat.KEY_MIME);
      if (mime != null && mime.startsWith("audio/")) { track = i; in = f; break; }
    }
    if (track < 0) throw new IOException("no audio track");
    ex.selectTrack(track);
    MediaCodec codec = MediaCodec.createDecoderByType(in.getString(MediaFormat.KEY_MIME));
    codec.configure(in, null, null, 0);
    codec.start();
    int rate = in.getInteger(MediaFormat.KEY_SAMPLE_RATE), channels = in.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
    File out = new File(c.getCacheDir(), "transcribe.pcm");
    long limit = 16000L * 2 * 600;
    try (FileOutputStream pcm = new FileOutputStream(out)) {
      MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
      boolean inputDone = false, outputDone = false;
      long written = 0;
      while (!outputDone) {
        if (!inputDone) {
          int i = codec.dequeueInputBuffer(10000);
          if (i >= 0) {
            int n = ex.readSampleData(codec.getInputBuffer(i), 0);
            if (n < 0) { codec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); inputDone = true; }
            else { codec.queueInputBuffer(i, 0, n, ex.getSampleTime(), 0); ex.advance(); }
          }
        }
        int o = codec.dequeueOutputBuffer(info, 10000);
        if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
          MediaFormat f = codec.getOutputFormat();
          rate = f.getInteger(MediaFormat.KEY_SAMPLE_RATE);
          channels = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
        } else if (o >= 0) {
          ByteBuffer b = codec.getOutputBuffer(o).order(ByteOrder.LITTLE_ENDIAN);
          b.position(info.offset); b.limit(info.offset + info.size);
          ShortBuffer s = b.asShortBuffer();
          byte[] mono = new byte[s.remaining() / Math.max(1, channels) * 2];
          for (int k = 0, j = 0; j + 1 < mono.length; k += channels, j += 2) {
            int sum = 0;
            for (int ch = 0; ch < channels; ch++) sum += s.get(k + ch);
            short v = (short) (sum / channels);
            mono[j] = (byte) v; mono[j + 1] = (byte) (v >> 8);
          }
          if (written < limit) { pcm.write(mono); written += mono.length; }
          codec.releaseOutputBuffer(o, false);
          if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) outputDone = true;
        }
      }
    } finally {
      codec.stop(); codec.release(); ex.release();
    }
    format[0] = rate; format[1] = 1;
    return out;
  }

  static void listen(Context c, File pcm, int[] format, String key) {
    try {
      SpeechRecognizer r = SpeechRecognizer.createOnDeviceSpeechRecognizer(c);
      ParcelFileDescriptor fd = ParcelFileDescriptor.open(pcm, ParcelFileDescriptor.MODE_READ_ONLY);
      StringBuilder text = new StringBuilder();
      r.setRecognitionListener(new RecognitionListener() {
        public void onReadyForSpeech(Bundle b) {}
        public void onBeginningOfSpeech() {}
        public void onRmsChanged(float v) {}
        public void onBufferReceived(byte[] b) {}
        public void onEndOfSpeech() {}
        public void onPartialResults(Bundle b) {}
        public void onEvent(int t, Bundle b) {}
        public void onSegmentResults(Bundle b) { add(text, b); }
        public void onEndOfSegmentedSession() { finish(text.length() == 0 ? "No speech found" : text.toString()); }
        public void onError(int code) {
          finish(text.length() > 0 ? text.toString() : code == SpeechRecognizer.ERROR_NO_MATCH || code == SpeechRecognizer.ERROR_SPEECH_TIMEOUT ? "No speech found" : "Transcription failed (speech error " + code + ")");
        }
        public void onResults(Bundle b) { add(text, b); finish(text.length() == 0 ? "No speech found" : text.toString()); }
        void finish(String result) {
          try { fd.close(); } catch (IOException e) {}
          r.destroy();
          pcm.delete();
          done(c, key, result);
        }
      });
      Intent i = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
          .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
          .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
          .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, fd)
          .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, format[1])
          .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
          .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, format[0])
          .putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE);
      r.startListening(i);
    } catch (Exception e) {
      done(c, key, "Transcription failed: " + e.getMessage());
    }
  }

  static void add(StringBuilder text, Bundle b) {
    ArrayList<String> said = b == null ? null : b.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
    if (said != null && !said.isEmpty() && !said.get(0).isEmpty()) text.append(text.length() > 0 ? " " : "").append(said.get(0));
  }
}
