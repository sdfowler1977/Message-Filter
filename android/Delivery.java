package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.provider.Telephony;
import android.telephony.*;
import java.util.*;
import org.json.*;

public final class Delivery extends BroadcastReceiver {
  static boolean primary(Context c) {
    return c.getPackageName().equals(Telephony.Sms.getDefaultSmsPackage(c));
  }

  static void incoming(Context c, String sender, String body, long time, int sub) {
    ContentValues v = new ContentValues();
    v.put("address", sender);
    v.put("body", body);
    v.put("date", time);
    v.put("date_sent", time);
    v.put("read", 0);
    v.put("seen", 0);
    if (sub >= 0) v.put("sub_id", sub);
    if (c.getContentResolver().insert(Telephony.Sms.Inbox.CONTENT_URI, v) == null)
      throw new IllegalStateException("Unable to save SMS to system inbox");
  }

  static void send(Context c, String number, String body) throws Exception {
    synchronized(DispatchJob.class){DispatchJob.change(c,a("manual",number));sendNow(c,number,body);}
  }
  static void sendNow(Context c,String number,String body)throws Exception{
    invoke("compose_check","number",number);
    number=DispatchJob.norm(number);
    if (!primary(c)) throw new Exception("Choose Spam Denied as the SMS app to send directly");
    if (number.trim().isEmpty() || body.trim().isEmpty())
      throw new Exception("Enter a number and message");
    SmsManager sm = SmsManager.getDefault();
    ArrayList<String> parts = sm.divideMessage(body);
    long now = System.currentTimeMillis();
    long id = insert(number, body, now, "Sent", j("category", 0, "reason", "Sending"), 1, 0);
    if (id < 0) throw new Exception("Already queued");
    ContentValues record = new ContentValues();
    record.put("address", number);
    record.put("body", body);
    record.put("date", now);
    record.put("read", 1);
    record.put("type", Telephony.Sms.MESSAGE_TYPE_OUTBOX);
    Uri uri = null;
    try {
      uri = c.getContentResolver().insert(Telephony.Sms.CONTENT_URI, record);
      if (uri == null) throw new Exception("System outbox unavailable");
      ArrayList<PendingIntent> callbacks = new ArrayList<>();
      for (int i = 0; i < parts.size(); i++) {
        Intent result =
            new Intent(c, Delivery.class)
                .setData(Uri.parse("localfilter://sent/" + id + "/" + i))
                .putExtra("id", id)
                .putExtra("uri", uri.toString())
                .putExtra("count", parts.size());
        callbacks.add(
            PendingIntent.getBroadcast(
                c, 0, result, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT));
      }
      if(parts.size()==1)sm.sendTextMessage(number,null,body,callbacks.get(0),null);
      else sm.sendMultipartTextMessage(number, null, parts, callbacks, null);
    } catch (Exception e) {
      finish(c, id, uri, false);
      throw e;
    }
  }

  static void finish(Context c, long id, Uri uri, boolean ok) {
    db.execSQL(
        "UPDATE messages SET reason=? WHERE id=?",
        new Object[] {ok ? "Sent to network" : "Send failed", id});
    ContentValues cv = new ContentValues();
    cv.put("type", ok ? Telephony.Sms.MESSAGE_TYPE_SENT : Telephony.Sms.MESSAGE_TYPE_FAILED);
    if (uri != null) c.getContentResolver().update(uri, cv, null, null);
    refresh(c);
  }

  public void onReceive(Context c, Intent data) {
    init(c);
    long id = data.getLongExtra("id", -1);
    String key = "sent:" + id;
    try {
      int n = p.getInt(key, 0);
      if (n < 0) return;
      boolean ok = getResultCode() == Activity.RESULT_OK;
      if (!ok || n + 1 >= data.getIntExtra("count", 1)) {
        p.edit().putInt(key, -1).apply();
        finish(c, id, Uri.parse(data.getStringExtra("uri")), ok);
      } else p.edit().putInt(key, n + 1).apply();
    } catch (Exception e) {
      error(c, e);
    }
  }

  public static final class Quick extends Service {
    public IBinder onBind(Intent in) {
      return null;
    }

    public int onStartCommand(Intent in, int flags, int id) {
      try {
        init(this);
        if ("android.intent.action.RESPOND_VIA_MESSAGE".equals(in.getAction()))
          send(this, in.getData().getSchemeSpecificPart(), in.getStringExtra(Intent.EXTRA_TEXT));
      } catch (Exception e) {
        error(this, e);
      } finally {
        stopSelf(id);
      }
      return START_NOT_STICKY;
    }
  }

  public static final class Media extends BroadcastReceiver {
    public void onReceive(Context c, Intent in) {
      if (!Telephony.Sms.Intents.WAP_PUSH_DELIVER_ACTION.equals(in.getAction())) return;
      init(c);
      try {
        byte[] pdu = in.getByteArrayExtra("data");
        if (pdu == null) return;
        long t = System.currentTimeMillis();
        db.execSQL(
            "CREATE TABLE IF NOT EXISTS media(stamp INTEGER PRIMARY KEY,pdu BLOB,subscription"
                + " INTEGER)");
        db.execSQL(
            "INSERT INTO media VALUES(?,?,?)",
            new Object[] {t, pdu, in.getIntExtra("subscription", -1)});
        receive(
            c,
            "Carrier",
            "Multimedia message available. Open MMS attachments to download it over your carrier network.",
            t,
            "SMS",
            true);
      } catch (Exception e) {
        error(c, e);
      }
    }
  }
}
