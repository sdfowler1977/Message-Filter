package local.filter;

import static local.filter.Core.*;

import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import java.io.*;
import java.security.*;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.*;
import org.json.*;

final class Files {
  static byte[] nonce(byte[] prefix, int seq) {
    return java.nio.ByteBuffer.allocate(12).put(prefix).putInt(seq).array();
  }

  static SecretKeySpec derive(String pw, byte[] salt) throws Exception {
    PBEKeySpec spec = new PBEKeySpec(pw.toCharArray(), salt, 210000, 256);
    try {
      return new SecretKeySpec(
          SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).getEncoded(),
          "AES");
    } finally {
      spec.clearPassword();
    }
  }

  static byte[] crypt(int mode, SecretKeySpec key, byte[] iv, byte[] data) throws IOException {
    try {
      Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
      cipher.init(mode, key, new GCMParameterSpec(128, iv));
      return cipher.doFinal(data);
    } catch (Exception e) {
      throw new IOException("Wrong password or damaged backup", e);
    }
  }

  static class Blocks extends OutputStream {
    DataOutputStream out;
    SecretKeySpec key;
    byte[] prefix = new byte[8];
    int seq = 0, used = 0;
    byte[] buf = new byte[65536];

    Blocks(OutputStream o, String password) throws Exception {
      out = new DataOutputStream(o);
      byte[] salt = new byte[16];
      SecureRandom rng = new SecureRandom();
      rng.nextBytes(salt);
      rng.nextBytes(prefix);
      out.write(2);
      out.write(salt);
      out.write(prefix);
      key = derive(password, salt);
    }

    public void write(int b) throws IOException {
      buf[used++] = (byte) b;
      if (used == buf.length) block();
    }

    void block() throws IOException {
      byte[] data = crypt(1, key, nonce(prefix, seq++), Arrays.copyOf(buf, used));
      out.writeInt(data.length);
      out.write(data);
      used = 0;
    }

    void finish() throws IOException {
      if (used > 0) block();
      block();
      out.flush();
    }
  }

  static class Plain extends InputStream {
    DataInputStream source;
    SecretKeySpec key;
    byte[] prefix = new byte[8];
    int seq = 0;
    ByteArrayInputStream data = new ByteArrayInputStream(new byte[0]);
    boolean done = false;

    Plain(DataInputStream input, String password) throws Exception {
      source = input;
      byte[] salt = new byte[16];
      source.readFully(salt);
      source.readFully(prefix);
      key = derive(password, salt);
    }

    boolean availableBlock() throws IOException {
      if (done) return false;
      if (data.available() > 0) return true;
      int len = source.readInt();
      if (len < 16 || len > 65552) throw new IOException("Invalid block");
      byte[] buf = new byte[len];
      source.readFully(buf);
      byte[] decoded = crypt(2, key, nonce(prefix, seq++), buf);
      if (decoded.length == 0) {
        done = true;
        if (source.read() != -1) throw new IOException("Unexpected backup data");
        return false;
      }
      data = new ByteArrayInputStream(decoded);
      return true;
    }

    public int read() throws IOException {
      return availableBlock() ? data.read() : -1;
    }

    public int read(byte[] b, int n, int l) throws IOException {
      return l == 0 ? 0 : availableBlock() ? data.read(b, n, l) : -1;
    }
  }

  static final String[] settings = {
    "hub", "attack", "archive", "group", "mute", "dismiss", "alert0", "alert1", "alert2", "alert3",
    "alert4", "auto"
  };

  static JSONObject prefs() throws Exception {
    JSONObject settingsOut = new JSONObject();
    for (String k : settings) if (p.contains(k)) settingsOut.put(k, on(k));
    return settingsOut.put("filterOptions", filters());
  }

  static String quoted(String x) {
    return "\"" + (x.matches("(?s)^[\\s]*[=+@-].*") ? "'" : "") + x.replace("\"", "\"\"") + "\"";
  }

  static void write(Context c, Uri uri, int kind, String password) throws Exception {
    try (OutputStream out = c.getContentResolver().openOutputStream(uri, "wt")) {
      if (out == null) throw new IOException("Cannot open destination");
      if (kind == 3) {
        out.write(
            j(
                    "format",
                    1,
                    "settings",
                    prefs(),
                    "rules",
                    savedRules(),
                    "threads",
                    Runtime.getRuntime().availableProcessors(),
                    "records",
                    query("SELECT count(*) FROM messages").getJSONArray(0).getInt(0))
                .toString(2)
                .getBytes("UTF-8"));
        return;
      }
      OutputStream target = out;
      if (kind == 2) target = new Blocks(out, password);
      try (Writer w = new BufferedWriter(new OutputStreamWriter(target, "UTF-8"));
          Cursor rows =
              db.rawQuery(
                  "SELECT "
                      + cols
                      + ",EXISTS(SELECT 1 FROM local_sms WHERE message_id=messages.id) FROM"
                      + " messages ORDER BY id",
                  null)) {
        w.write(
            kind == 1
                ? "sender,body,category,time_ms,source,reason,read,archived\r\n"
                : j("version", 2, "rules", savedRules(), "preferences", prefs()).toString() + "\n");
        while (rows.moveToNext()) {
          JSONArray row =
              a(
                  rows.getString(0),
                  rows.getString(1),
                  rows.getInt(2),
                  rows.getLong(3),
                  rows.getString(4),
                  rows.getString(5),
                  rows.getInt(6),
                  rows.getInt(7),
                  rows.getInt(9));
          if (kind == 2) w.write(row.toString() + "\n");
          else {
            for (int i = 0; i < 8; i++) {
              if (i > 0) w.write(",");
              w.write(quoted(i == 2 ? cats[row.getInt(2)] : row.getString(i)));
            }
            w.write("\r\n");
          }
        }
        w.flush();
        if (kind == 2) ((Blocks) target).finish();
      }
    }
  }

  static int restore(Context c, Uri uri, String password) throws Exception {
    int count = 0;
    JSONObject pref;
    try (DataInputStream in = new DataInputStream(c.getContentResolver().openInputStream(uri))) {
      if (in.read() != 2) throw new IOException("Unsupported backup");
      BufferedReader reader =
          new BufferedReader(new InputStreamReader(new Plain(in, password), "UTF-8"));
      JSONObject header = new JSONObject(reader.readLine());
      int version = header.getInt("version");
      if (version != 1 && version != 2) throw new IOException("Unsupported version");
      pref = header.getJSONObject("preferences");
      JSONArray rs = header.getJSONArray("rules");
      db.beginTransaction();
      try {
        for (int i = 0; i < rs.length(); i++) {
          JSONArray saved = rs.getJSONArray(i);
          String kind = saved.getString(0);
          if (kind.equals("Calls")) continue;
          // Old backups lack row IDs. Import their area rules paused for review.
          if (version == 1 && kind.equals("Area")
              && query("SELECT 1 FROM rules WHERE kind='Area' AND value=?", saved.getString(1)).length() > 0)
            continue;
          saveRule(saved, -1, version == 1 ? !kind.equals("Area") : saved.getInt(3) == 1);
        }
        String line;
        while ((line = reader.readLine()) != null) {
          JSONArray r = new JSONArray(line);
          int cat = r.getInt(2);
          if (cat < 0 || cat >= 5) throw new IOException("Invalid category");
          long inserted =
              insert(
                  r.getString(0),
                  r.getString(1),
                  r.getLong(3),
                  r.getString(4),
                  j("category", cat, "reason", r.getString(5)),
                  r.getInt(6),
                  r.getInt(7));
          if (inserted > 0) {
            count++;
            if (r.optInt(8) == 1 && r.getString(4).equals("SMS"))
              db.execSQL("INSERT INTO local_sms VALUES(?,-1)", new Object[] {inserted});
          }
        }
        db.setTransactionSuccessful();
      } finally {
        db.endTransaction();
      }
    }
    SharedPreferences.Editor edit = p.edit();
    for (String k : settings) if (pref.has(k)) edit.putBoolean(k, pref.getBoolean(k));
    if (pref.optJSONObject("filterOptions") != null)
      edit.putString("filterOptions", pref.getJSONObject("filterOptions").toString());
    edit.apply();
    return count;
  }
}
