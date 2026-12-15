package local.filter;

import android.app.*;
import android.content.*;
import android.database.*;
import android.database.sqlite.*;
import android.provider.Telephony;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

class Core {
  static {
    System.loadLibrary("filter");
  }

  static native String call(String json);

  static final String[] cats = {"General", "Promotion", "Notification", "Transaction", "Junk"};
  static final ExecutorService io = Executors.newSingleThreadExecutor();
  static final ExecutorService models = Executors.newFixedThreadPool(2);
  static SQLiteDatabase db;
  static SharedPreferences p;

  static synchronized void init(Context c) {
    if (db != null) return;
    p = c.getSharedPreferences("preferences", 0);
    db = c.openOrCreateDatabase("inbox", 0, null);
    db.enableWriteAheadLogging();
    db.execSQL(
        "CREATE TABLE IF NOT EXISTS local_sms(message_id INTEGER PRIMARY KEY,subscription"
            + " INTEGER)");
    db.execSQL(
        "CREATE TABLE IF NOT EXISTS messages(id INTEGER PRIMARY KEY,sender TEXT,body TEXT,category"
            + " INTEGER,stamp INTEGER,source TEXT,reason TEXT,seen INTEGER DEFAULT 0,archived"
            + " INTEGER DEFAULT 0,UNIQUE(sender,body,stamp,source))");
    db.execSQL("CREATE INDEX IF NOT EXISTS dates ON messages(stamp DESC)");
    db.execSQL("CREATE TABLE IF NOT EXISTS decisions(message_id INTEGER PRIMARY KEY,"
        + " past INTEGER,intent TEXT,pending INTEGER)");
    db.execSQL(
        "CREATE TABLE IF NOT EXISTS rules(id INTEGER PRIMARY KEY,kind TEXT,value TEXT,category"
            + " INTEGER,UNIQUE(kind,value))");
    if (db.getVersion() < 2) {
      db.beginTransaction();
      try {
        db.execSQL("ALTER TABLE rules ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1");
        // Version 1 inserted two paired presets before the first user rule.
        // Edits used INSERT OR REPLACE and therefore received new row IDs.
        // Retain the untouched preset rows outside the active rule collection.
        if (p.getBoolean("areaDefaults", false))
          db.execSQL("UPDATE rules SET kind='PresetArchive',enabled=0 WHERE kind='Area'"
              + " AND EXISTS (SELECT 1 FROM rules AS pair WHERE pair.kind='Calls'"
              + " AND pair.value=rules.value AND pair.id=rules.id+1 AND"
              + " ((rules.id=1 AND rules.category=4 AND pair.category=2) OR"
              + " (rules.id=3 AND rules.category=1 AND pair.category=1)))");
        db.setVersion(2);
        db.setTransactionSuccessful();
      } finally {
        db.endTransaction();
      }
    }
    if (db.getVersion() < 3) {
      db.beginTransaction();
      try {
        db.execSQL("ALTER TABLE decisions ADD COLUMN due INTEGER DEFAULT 0");
        db.execSQL("ALTER TABLE decisions ADD COLUMN tries INTEGER DEFAULT 0");
        db.execSQL("ALTER TABLE decisions ADD COLUMN detail TEXT DEFAULT ''");
        db.execSQL("ALTER TABLE decisions ADD COLUMN peer TEXT DEFAULT ''");
        db.execSQL("ALTER TABLE decisions ADD COLUMN route TEXT DEFAULT ''");
        db.execSQL("CREATE INDEX IF NOT EXISTS queued ON decisions(pending,due)");
        db.setVersion(3);
        db.setTransactionSuccessful();
      } finally {db.endTransaction();}
    }
  }

  static String get(String key) {
    return p.getString(key, "");
  }

  static boolean on(String key) {
    return p.getBoolean(key, false);
  }

  static JSONArray a(Object... o) {
    return new JSONArray(Arrays.asList(o));
  }

  static JSONObject j(Object... o) {
    try {
      JSONObject v = new JSONObject();
      for (int i = 0; i < o.length; i += 2) v.put((String) o[i], o[i + 1]);
      return v;
    } catch (Exception e) {
      throw new IllegalArgumentException(e);
    }
  }

  static JSONArray query(String sql, String... args) {
    JSONArray out = new JSONArray();
    try (Cursor c = db.rawQuery(sql, args)) {
      while (c.moveToNext()) {
        JSONArray row = new JSONArray();
        for (int i = 0; i < c.getColumnCount(); i++)
          if (c.getType(i) == Cursor.FIELD_TYPE_INTEGER) row.put(c.getLong(i));
          else row.put(c.getString(i));
        out.put(row);
      }
    }
    return out;
  }

  static final String MESSAGE_RULES = "kind NOT IN ('Calls','PresetArchive')";

  static JSONArray rules() {
    return query("SELECT kind,value,category FROM rules WHERE enabled=1 AND " + MESSAGE_RULES + " ORDER BY id");
  }

  static JSONArray savedRules() {
    return query("SELECT kind,value,category,enabled FROM rules WHERE " + MESSAGE_RULES + " ORDER BY id");
  }

  static JSONObject filters() throws JSONException {
    return new JSONObject(p.getString("filterOptions", "{}"));
  }

  static Object invoke(String op, Object... fields) throws Exception {
    JSONObject req = j(fields).put("op", op);
    if (op.equals("areas") || op.equals("classify") || op.equals("batch")
        || op.equals("screen") || op.equals("screen_batch")
        || op.equals("preview") || op.equals("samples") || op.equals("audit"))
      req.put("rules", rules()).put("filters", filters()).put("attack", on("attack"));
    JSONObject r = new JSONObject(call(req.toString()));
    if (r.has("error")) throw new IllegalArgumentException(r.getString("error"));
    return r.get("result");
  }

  static void rule(JSONArray r) throws Exception {
    saveRule(r, -1, true);
  }

  static void saveRule(JSONArray r, long original, boolean enabled) throws Exception {
    invoke("validate", "rule", r);
    if ("Calls".equals(r.getString(0))) throw new Exception("Only message rules are supported");
    db.beginTransaction();
    try {
      if (original > 0) {
        if (query("SELECT id FROM rules WHERE kind=? AND value=? AND id<>?",
                r.getString(0), r.getString(1), "" + original).length() > 0)
          throw new Exception("That rule already exists. Edit the saved rule instead.");
        db.execSQL("DELETE FROM rules WHERE id=?", new Object[] {original});
      }
      db.execSQL("INSERT OR REPLACE INTO rules(kind,value,category,enabled) VALUES(?,?,?,?)",
          new Object[] {r.getString(0), r.getString(1), r.getInt(2), enabled ? 1 : 0});
      db.setTransactionSuccessful();
    } finally {
      db.endTransaction();
    }
  }

  static final String cols = "sender,body,category,stamp,source,reason,seen,archived,id";

  static JSONArray row(long id) throws Exception {
    return query("SELECT " + cols + " FROM messages WHERE id=?", String.valueOf(id))
        .getJSONArray(0);
  }

  static long insert(
      String sender, String body, long stamp, String src, JSONObject decision, int seen, int arc)
      throws Exception {
    ContentValues v = new ContentValues();
    v.put("sender", sender);
    v.put("body", body);
    v.put("stamp", stamp);
    v.put("source", src);
    v.put("category", decision.getInt("category"));
    v.put("reason", decision.getString("reason"));
    v.put("seen", seen);
    v.put("archived", arc);
    return db.insertWithOnConflict("messages", null, v, SQLiteDatabase.CONFLICT_IGNORE);
  }

  static void receive(Context c, String sender, String body, long stamp, String src, boolean notify)
      throws Exception {
    receive(c, sender, body, stamp, src, notify, false, -1);
  }

  static void receive(
      Context c,
      String sender,
      String body,
      long stamp,
      String src,
      boolean notify,
      boolean deliver,
      int sub)
      throws Exception {
    if (body == null || body.isEmpty()) return;
    if (sender == null) sender = "Unknown";
    JSONObject d;
    boolean sms = src.equals("SMS");
    Boolean prior = sms ? Smart.replied(c, sender, stamp, -1) : null;
    try {
      d = sms ? Smart.classify(a(sender, body, "sms"), prior, "")
          : (JSONObject) invoke("classify", "message", a(sender, body, "chat"));
    } catch (Exception e) {
      error(c, e);
      d = j("category", 0, "reason", "Unclassified · see Diagnostics");
    }
    int cat = d.getInt("category");
    boolean hold = deliver && cat == 4 && on("localJunk");
    long id;
    try {
      db.beginTransaction();
      try {
        id = insert(sender, body, stamp, src, d, 0, cat == 4 && on("archive") ? 1 : 0);
        if (sms) Smart.remember(id, prior, d);
        if (deliver && id >= 0) db.execSQL("INSERT INTO local_sms VALUES(?,?)", new Object[] {id, sub});
        db.setTransactionSuccessful();
      } finally {
        db.endTransaction();
      }
    } catch (Exception failure) {
      if (deliver) Delivery.incoming(c, sender, body, stamp, sub);
      throw failure;
    }
    if (id < 0) return;
    if (deliver && !hold) {
      try {
        Delivery.incoming(c, sender, body, stamp, sub);
        db.execSQL("DELETE FROM local_sms WHERE message_id=?", new Object[] {id});
      } catch (Exception unavailable) {
        error(c, unavailable);
      }
    }
    if (sms && d.optBoolean("review")) Smart.drain(c);
    refresh(c);
    if (!notify || !p.getBoolean("alert" + cat, cat != 4 && cat != 1)) return;
    NotificationManager nm = c.getSystemService(NotificationManager.class);
    String channel = "messages" + cat;
    nm.createNotificationChannel(new NotificationChannel(channel, cats[cat], cat == 4 ? 2 : 3));
    int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
    PendingIntent open =
        PendingIntent.getActivity(
            c, (int) id, new Intent(c, Notice.class).putExtra("row", id), flags);
    Notification.Builder b =
        new Notification.Builder(c, channel)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(cats[cat] + " · " + sender)
            .setContentText(body)
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setAutoCancel(true);
    for (String name : new String[] {"Read", "Trust"})
      b.addAction(
          new Notification.Action.Builder(
                  (android.graphics.drawable.Icon) null,
                  name,
                  PendingIntent.getBroadcast(
                      c,
                      (int) id,
                      new Intent(c, Action.class).setAction(name).putExtra("row", id),
                      flags))
              .build());
    nm.notify((int) id, b.build());
  }

  static void mark(Context c, long id, boolean read) {
    db.execSQL("UPDATE messages SET seen=? WHERE id=?", new Object[] {read ? 1 : 0, id});
    Context app = c.getApplicationContext();
    io.execute(
        () -> {
          try {
            if (!Delivery.primary(app)) return;
            JSONArray m = row(id);
            if (!m.getString(4).equals("SMS")) return;
            ContentValues change = new ContentValues();
            change.put("read", read ? 1 : 0);
            change.put("seen", read ? 1 : 0);
            app.getContentResolver()
                .update(
                    Telephony.Sms.Inbox.CONTENT_URI,
                    change,
                    "address=? AND date=? AND body=?",
                    new String[] {m.getString(0), m.getString(3), m.getString(1)});
          } catch (Exception ex) {
            error(app, ex);
          }
        });
  }

  static void refresh(Context c) {
    c.sendBroadcast(new Intent("local.filter.UPDATE").setPackage(c.getPackageName()));
  }

  static void error(Context c, Throwable e) {
    p.edit()
        .putString("last", new Date() + " · " + e.getClass().getSimpleName() + " " + e.getMessage())
        .apply();
    refresh(c);
  }

  static int bulk(boolean apply, JSONArray rule) throws Exception {
    return bulk(apply, rule, null);
  }

  static int bulk(boolean apply, JSONArray rule, StringBuilder samples) throws Exception {
    return bulk(apply, rule, samples, -1);
  }

  static int bulk(boolean apply, JSONArray rule, StringBuilder samples, long original) throws Exception {
    int changed = 0;
    long last = 0;
    db.beginTransaction();
    try {
      // Preview uses the same rule replacement as Save and rolls it back.
      if (rule != null) saveRule(rule, original, true);
      while (true) {
        JSONArray rows =
            query(
                "SELECT "
                    + cols
                    + ",past,intent,peer FROM messages LEFT JOIN decisions ON message_id=id"
                    + " WHERE id>? AND source!='Sent' ORDER BY id LIMIT 256",
                "" + last);
        if (rows.length() == 0) break;
        JSONArray results = (JSONArray) invoke("screen_batch", "rows", rows);
        for (int i = 0; i < rows.length(); i++) {
          JSONArray m = rows.getJSONArray(i);
          last = m.getLong(8);
          JSONObject d = results.getJSONObject(i);
          int cat = d.getInt("category");
          if (m.getInt(2) != cat) {
            changed++;
            if (samples != null && changed <= 8) {
              String body = m.getString(1);
              samples
                  .append("\n\n")
                  .append(m.getString(0))
                  .append("  ·  ")
                  .append(cats[m.getInt(2)])
                  .append(" → ")
                  .append(cats[cat])
                  .append("\n")
                  .append(body.substring(0, Math.min(95, body.length())));
            }
          }
          if (apply)
            db.execSQL(
                "UPDATE messages SET category=?,reason=? WHERE id=?",
                new Object[] {cat, d.getString("reason"), last});
        }
      }
      if (apply) db.setTransactionSuccessful();
      return changed;
    } finally {
      db.endTransaction();
    }
  }

  static JSONObject testRecent(Context c, int limit, String keywords) throws Exception {
    if (limit < 1 || limit > 200) throw new IllegalArgumentException("Choose 1–200 messages");
    JSONArray rows = new JSONArray();
    try (Cursor cursor =
        c.getContentResolver()
            .query(
                Telephony.Sms.Inbox.CONTENT_URI,
                new String[] {"address", "body"},
                null,
                null,
                "date DESC, _id DESC")) {
      if (cursor == null) throw new Exception("SMS inbox unavailable");
      while (rows.length() < limit && cursor.moveToNext()) {
        if (!cursor.isNull(1))
          rows.put(a(cursor.isNull(0) ? "" : cursor.getString(0), cursor.getString(1)));
      }
    }
    return (JSONObject) invoke("audit", "rows", rows, "keywords", keywords);
  }

  static int history(Context c) throws Exception {
    int count = 0;
    try (Cursor cursor =
        c.getContentResolver()
            .query(
                Telephony.Sms.Inbox.CONTENT_URI,
                new String[] {"address", "body", "date", "read"},
                null,
                null,
                "date DESC")) {
      if (cursor == null) throw new Exception("SMS inbox unavailable");
      while (!cursor.isAfterLast()) {
        JSONArray batch = new JSONArray();
        while (batch.length() < 256 && cursor.moveToNext())
          batch.put(
              a(
                  cursor.isNull(0) ? "Unknown" : cursor.getString(0),
                  cursor.isNull(1) ? "" : cursor.getString(1),
                  cursor.getLong(2),
                  cursor.getInt(3)));
        if (batch.length() == 0) break;
        JSONArray results = (JSONArray) invoke("batch", "rows", batch);
        db.beginTransaction();
        try {
          for (int i = 0; i < batch.length(); i++) {
            JSONArray m = batch.getJSONArray(i);
            if (insert(
                    m.getString(0),
                    m.getString(1),
                    m.getLong(2),
                    "SMS",
                    results.getJSONObject(i),
                    m.getInt(3),
                    0)
                > 0) count++;
          }
          db.setTransactionSuccessful();
        } finally {
          db.endTransaction();
        }
      }
    }
    return count;
  }
}
