package local.filter;

import static local.filter.Core.*;

import android.content.*;
import android.database.Cursor;
import android.provider.Telephony;
import android.telephony.PhoneNumberUtils;
import org.json.*;

// Review state stores validated intent labels separately from the original text.
final class Smart {
  static volatile boolean visible;

  static boolean allowed(String key) {
    try {
      JSONObject f = filters();
      return f.optBoolean("automatic", true) && f.optBoolean("smart", true)
          && f.optBoolean(key, true);
    } catch (JSONException e) {
      return false;
    }
  }

  static Boolean replied(Context c, String sender, long when, long thread) {
    if (!allowed("conversation")) return null;
    try {
      String digits=PhoneNumberUtils.normalizeNumber(sender);
      String alternate = digits.matches("[+]1[2-9][0-9]{9}") ? digits.substring(2)
          : digits.matches("[2-9][0-9]{9}") ? "+1" + digits : sender;
      if (query("SELECT 1 FROM messages WHERE source='Sent' AND sender IN (?,?) AND stamp<?"
              + " AND reason='Sent to network' AND lower(trim(body)) NOT IN ('stop','unsubscribe','end','quit','stopall','cancel') LIMIT 1",
              sender, alternate, Long.toString(when)).length() != 0) return true;
      if (c.checkSelfPermission("android.permission.READ_SMS") != 0) return null;
      String match = thread > 0 ? "thread_id=?" : "address IN (?,?)";
      String value = Long.toString(thread);
      String[] args = thread > 0 ? new String[]{value,Long.toString(when)}
          : new String[]{sender,alternate,Long.toString(when)};
      try (Cursor cur = c.getContentResolver().query(Telephony.Sms.Sent.CONTENT_URI,
          new String[]{"body"}, match + " AND date<?", args, "date DESC")) {
        if (cur == null) return null;
        while (cur.moveToNext()) {
          String text = cur.getString(0);
          if (text != null && !text.trim().matches("(?i)(stop|end|unsubscribe|stopall|cancel|quit|)\\W*"))
            return true;
        }
      }
      if (thread > 0) {
        try (Cursor cur = c.getContentResolver().query(Telephony.Mms.Sent.CONTENT_URI,
            new String[]{"_id"}, "thread_id=? AND date<?",
            new String[]{value,Long.toString(when/1000)}, null)) {
          if (cur == null) return null;
          if (cur.moveToFirst()) return true;
        }
      }
      return false;
    } catch (Exception ignored) { return null; }
  }

  static JSONObject classify(JSONArray row, Boolean prior, String intent) throws Exception {
    return (JSONObject) invoke("screen", "message", row, "replied", prior, "intent", intent,
        "configured", !Models.autoRoute().isEmpty());
  }

  static String predict(Context c, String body, Boolean prior) throws Exception {
    String prompt = (String) invoke("intent_prompt", "body", body, "replied", prior);
    String raw = Models.local(c, prompt, 16);
    String label = (String) invoke("intent_label", "answer", raw);
    if (label.isEmpty()) throw new IllegalStateException("Unrecognized model output");
    return label;
  }

  static String preview(Context c, JSONArray row) throws Exception {
    Boolean prior = row.length() > 5 ? replied(c, row.getString(0), row.getLong(3), row.getLong(5)) : null;
    JSONObject first = classify(row, prior, "");
    String summary = "Delivery estimate · " + first.getString("name") + "\n" + first.getString("reason");
    summary += "\nPrior reply · " + (prior == null ? "unknown" : prior ? "yes" : "none found");
    if (!allowed("deviceIntent")) return summary + "\nOn-device AI review is off.";
    String label;
    try {
      label = predict(c, row.getString(1), prior);
    } catch (Exception e) {
      return summary + "\nAICore unavailable or unclear · kept the local decision.";
    }
    JSONObject result = classify(row, prior, label);
    return summary + "\n\nAICore · " + label + "\nDecision · " + result.getString("name")
        + "\n" + result.getString("reason");
  }

  static void remember(long id, Boolean prior, JSONObject result) {
    if (id < 0) return;
    int past = prior == null ? -1 : prior ? 1 : 0;
    String binding=Models.autoRoute().isEmpty() ? "" : get("routeId");
    db.execSQL("INSERT OR REPLACE INTO decisions(message_id,past,intent,pending,route) VALUES(?,?,'',?,?)",
        new Object[]{id,past,result.optBoolean("review") ? 1 : 0,binding});
  }

  static void drain(Context context) {
    ReviewJob.wake(context.getApplicationContext());
  }
}
