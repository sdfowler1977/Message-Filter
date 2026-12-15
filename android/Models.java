package local.filter;

import static local.filter.Core.*;

import android.content.*;
import android.security.keystore.*;
import android.util.Base64;
import com.google.mlkit.genai.common.*;
import com.google.mlkit.genai.prompt.*;
import com.google.mlkit.genai.prompt.java.GenerativeModelFutures;
import java.io.*;
import java.net.*;
import java.security.KeyStore;
import java.util.*;
import java.util.concurrent.*;
import javax.crypto.*;
import javax.crypto.spec.*;
import org.json.*;

final class Models {
  private static GenerativeModelFutures device;

  private static synchronized GenerativeModelFutures client(Context c) {
    if (device == null) {
      com.google.mlkit.common.MlKit.initialize(c.getApplicationContext());
      device = GenerativeModelFutures.from(Generation.INSTANCE.getClient());
    }
    return device;
  }

  static String status(Context c, boolean download) throws Exception {
    GenerativeModelFutures d = client(c);
    int state = d.checkStatus().get(25, TimeUnit.SECONDS);
    if (state == FeatureStatus.AVAILABLE) return "Device model ready";
    if (state == FeatureStatus.DOWNLOADING) return "Model download in progress";
    if (state != FeatureStatus.DOWNLOADABLE) return "Device model unavailable";
    if (!download) return "Model download available";
    d.download(
            new DownloadCallback() {
              public void onDownloadStarted(long n) {}

              public void onDownloadProgress(long n) {
                p.edit().putString("device", "Downloaded " + n / 1048576 + " MB").apply();
                refresh(c);
              }

              public void onDownloadCompleted() {}

              public void onDownloadFailed(GenAiException e) {
                error(c, e);
              }
            })
        .get(30, TimeUnit.MINUTES);
    return status(c, false);
  }

  static synchronized String local(Context c, String prompt) throws Exception {
    String ready = status(c, false);
    if (!ready.equals("Device model ready")) throw new IOException(ready);
    Content.Builder text = new Content.Builder().role(Content.Role.USER);
    text.text(prompt);
    GenerateContentRequest.Builder b =
        new GenerateContentRequest.Builder(Collections.singletonList(text.build()));
    b.setMaxOutputTokens(512);
    b.setTemperature(0.2f);
    GenerateContentResponse response =
        client(c).generateContent(b.build()).get(100, TimeUnit.SECONDS);
    if (response.getCandidates().isEmpty()) throw new IOException("No local answer");
    String reply = response.getCandidates().get(0).getText();
    if (reply == null || reply.trim().isEmpty()) throw new IOException("Empty local answer");
    return reply;
  }

  static SecretKey secret() throws Exception {
    KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
    ks.load(null);
    if (ks.containsAlias("provider")) return (SecretKey) ks.getKey("provider", null);
    KeyGenerator gen = KeyGenerator.getInstance("AES", "AndroidKeyStore");
    gen.init(
        new KeyGenParameterSpec.Builder(
                "provider", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes("GCM")
            .setEncryptionPaddings("NoPadding")
            .build());
    return gen.generateKey();
  }

  static void save(String id, String key) throws Exception {
    Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
    cipher.init(Cipher.ENCRYPT_MODE, secret());
    cipher.updateAAD(id.getBytes("UTF-8"));
    p.edit()
        .putString(
            "key" + id,
            Base64.encodeToString(cipher.getIV(), 2)
                + "."
                + Base64.encodeToString(cipher.doFinal(key.getBytes("UTF-8")), 2))
        .apply();
  }

  static String token(String id) throws Exception {
    String[] v = get("key" + id).split("\\.");
    if (v.length != 2) throw new IOException("Configure a key in Models");
    Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
    cipher.init(Cipher.DECRYPT_MODE, secret(), new GCMParameterSpec(128, Base64.decode(v[0], 2)));
    cipher.updateAAD(id.getBytes("UTF-8"));
    return new String(cipher.doFinal(Base64.decode(v[1], 2)), "UTF-8");
  }

  static String cloud(String id, String prompt) throws Exception {
    boolean messages = id.equals("Anthropic");
    String model = get("model" + id);
    if (model.isEmpty()) throw new IOException("Choose a model ID first");
    String key = token(id);
    HttpURLConnection h =
        (HttpURLConnection)
            new URL(
                    messages
                        ? "https://api.anthropic.com/v1/messages"
                        : "https://api.openai.com/v1/chat/completions")
                .openConnection();
    try {
      h.setConnectTimeout(15000);
      h.setReadTimeout(90000);
      h.setInstanceFollowRedirects(false);
      h.setRequestMethod("POST");
      h.setDoOutput(true);
      h.setRequestProperty("Content-Type", "application/json");
      if (messages) {
        h.setRequestProperty("anthropic-version", "2023-06-01");
        h.setRequestProperty("x-api-key", key);
      } else h.setRequestProperty("Authorization", "Bearer " + key);
      JSONObject payload =
          j(
              "model",
              model,
              "messages",
              a(j("role", "user", "content", prompt)),
              messages ? "max_tokens" : "max_completion_tokens",
              1536);
      try (OutputStream out = h.getOutputStream()) {
        out.write(payload.toString().getBytes("UTF-8"));
      }
      if (h.getResponseCode() != 200)
        throw new IOException(
            id + " HTTP " + h.getResponseCode() + " · Check model, key and quota");
      StringBuilder result = new StringBuilder();
      try (Reader r = new InputStreamReader(h.getInputStream(), "UTF-8")) {
        char[] buf = new char[4096];
        int n;
        while ((n = r.read(buf)) != -1) {
          if (result.length() > 1048576) throw new IOException("Response too large");
          result.append(buf, 0, n);
        }
      }
      JSONObject obj = new JSONObject(result.toString());
      if (!messages)
        return obj.getJSONArray("choices")
            .getJSONObject(0)
            .getJSONObject("message")
            .getString("content");
      JSONArray parts = obj.getJSONArray("content");
      StringBuilder text = new StringBuilder();
      for (int i = 0; i < parts.length(); i++)
        text.append(parts.getJSONObject(i).optString("text", ""));
      if (text.length() == 0) throw new IOException("No answer");
      return text.toString();
    } finally {
      h.disconnect();
    }
  }
}
