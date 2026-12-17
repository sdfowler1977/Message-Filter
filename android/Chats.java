package local.filter;

import android.app.*;
import android.provider.Telephony;
import android.service.notification.*;

public class Chats extends NotificationListenerService {
  public void onNotificationPosted(StatusBarNotification sb) {
    Core.init(this);
    String src = sb.getPackageName();
    Notification n = sb.getNotification();
    if (src.equals(getPackageName()) || (n.flags & Notification.FLAG_GROUP_SUMMARY) != 0) return;
    boolean sms = src.equals(Telephony.Sms.getDefaultSmsPackage(this));
    // Apps that post message notifications are offered as chat sources even without a launcher icon.
    if (!sms && (Notification.CATEGORY_MESSAGE.equals(n.category) || chat(n))) {
      java.util.Set<String> seen = new java.util.TreeSet<>(Core.p.getStringSet("chatApps", new java.util.TreeSet<>()));
      if (seen.size() < 64 && seen.add(src)) Core.p.edit().putStringSet("chatApps", seen).apply();
    }
    if (!sms
        && (!Core.on("hub")
            || !Core.on("app:" + src)
            || !(Notification.CATEGORY_MESSAGE.equals(n.category) || chat(n)))) return;
    String[] m = message(n, sms);
    String sender = m[0], body = m[1];
    if (body.isEmpty()) return;
    if (!sms) remember(src, sender, n);
    if (sms) {
      if (!Notification.CATEGORY_MESSAGE.equals(n.category)) return;
      if (Core.on("dismiss")) cancelNotification(sb.getKey());
      else if (Core.on("mute"))
        Core.io.execute(
            () -> {
              try {
                Boolean prior = Smart.replied(this,sender,sb.getPostTime(),-1);
                if (Smart.classify(Core.a(sender,body),prior,"").getInt("category")==4)
                  cancelNotification(sb.getKey());
              } catch (Exception e) {
                Core.error(this, e);
              }
            });
      return;
    }
    Core.io.execute(
        () -> {
          try {
            String number = Core.contactNumber(this, sender);
            String who = number == null ? sender : DispatchJob.norm(number);
            remember(src, who, n);
            Core.receive(this, who, body, n.when > 0 ? n.when : sb.getPostTime(), src, false);
          } catch (Exception e) {
            Core.error(this, e);
          }
        });
  }
  // Chat apps post MessagingStyle; the newest message names who sent it, even in group chats.
  static String[] message(Notification n, boolean sms) {
    String sender = n.extras.getCharSequence(Notification.EXTRA_TITLE, "").toString();
    String body = n.extras.getCharSequence(Notification.EXTRA_TEXT, "").toString();
    android.os.Parcelable[] said = n.extras.getParcelableArray(Notification.EXTRA_MESSAGES);
    if (!sms && said != null && said.length > 0 && said[said.length - 1] instanceof android.os.Bundle) {
      android.os.Bundle last = (android.os.Bundle) said[said.length - 1];
      CharSequence who = last.getCharSequence("sender"), text = last.getCharSequence("text");
      if (who != null && who.length() > 0) sender = who.toString();
      if (text != null && text.length() > 0) body = text.toString();
    }
    return new String[] {sender, body};
  }
  // The newest reply action per chat, so automations can answer in the app itself.
  static final java.util.Map<String, Notification.Action> actions = new java.util.concurrent.ConcurrentHashMap<>();
  static void remember(String src, String sender, Notification n) {
    if (n.actions == null) return;
    for (Notification.Action a : n.actions) {
      RemoteInput[] in = a.getRemoteInputs();
      if (in != null && in.length > 0 && a.actionIntent != null) {
        if (actions.size() > 256) actions.clear();
        actions.put(src + "|" + sender, a);
        return;
      }
    }
  }
  static void reply(android.content.Context c, String src, String sender, String text) throws Exception {
    Notification.Action a = actions.get(src + "|" + sender);
    if (a == null) throw new Exception("chat notification expired");
    android.content.Intent fill = new android.content.Intent();
    android.os.Bundle results = new android.os.Bundle();
    for (RemoteInput r : a.getRemoteInputs()) results.putCharSequence(r.getResultKey(), text);
    RemoteInput.addResultsToIntent(a.getRemoteInputs(), fill, results);
    try {
      a.actionIntent.send(c, 0, fill);
    } catch (android.app.PendingIntent.CanceledException e) {
      actions.remove(src + "|" + sender);
      throw new Exception("chat notification expired");
    }
  }
  static boolean chat(Notification n) {
    return "android.app.Notification$MessagingStyle".equals(n.extras.getString(Notification.EXTRA_TEMPLATE));
  }
}
